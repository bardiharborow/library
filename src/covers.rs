//! Pictures of covers. They come from e-books, other catalogues and librarians, and are all kept as
//! JPEGs of a similar size.

use std::io::Cursor;

use anyhow::{Context, ensure};
use diesel::{prelude::*, sql_query, sql_types};
use diesel_async::{AsyncPgConnection, RunQueryDsl};
use image::{
    DynamicImage, ImageDecoder, ImageReader, Rgba, RgbaImage, codecs::jpeg::JpegEncoder,
    imageops::FilterType,
};
use tokio::sync::Semaphore;
use uuid::Uuid;

use crate::schema::{covers, instances};

/// The largest file to read.
pub const MAX_FILE: usize = 10 * 1024 * 1024;
/// Sharp enough at the size that pages show, on any screen.
const MAX_WIDTH: u32 = 600;
const MAX_HEIGHT: u32 = 900;
const QUALITY: u8 = 82;
/// Small files can hold huge pictures. This is enough for 33 megapixels.
const MAX_DECODED: u64 = 100_000_000;
/// Decoding needs a lot of memory, so only one picture is decoded at a time.
static DECODING: Semaphore = Semaphore::const_new(1);

/// Turns a picture from anywhere into one to keep.
pub async fn convert(file: Vec<u8>) -> anyhow::Result<Vec<u8>> {
    let permit = DECODING.acquire().await?;
    tokio::task::spawn_blocking(move || {
        // Moved here, because this keeps running even if the request is canceled.
        let _permit = permit;
        convert_now(&file)
    })
    .await?
}

fn convert_now(file: &[u8]) -> anyhow::Result<Vec<u8>> {
    let mut decoder = ImageReader::new(Cursor::new(file))
        .with_guessed_format()?
        .into_decoder()
        .context("unknown kind of picture")?;
    ensure!(
        decoder.total_bytes() <= MAX_DECODED,
        "the picture is too large"
    );
    // Phones save photos sideways, with a note to turn them.
    let orientation = decoder.orientation()?;
    let mut picture = DynamicImage::from_decoder(decoder).context("invalid picture")?;
    if picture.width().max(picture.height()) > MAX_HEIGHT
        || picture.width().min(picture.height()) > MAX_WIDTH
    {
        // Swapped for pictures that are turned below.
        let (width, height) = if picture.width() > picture.height() {
            (MAX_HEIGHT, MAX_WIDTH)
        } else {
            (MAX_WIDTH, MAX_HEIGHT)
        };
        picture = picture.resize(width, height, FilterType::CatmullRom);
    }
    picture.apply_orientation(orientation);
    if picture.color().has_alpha() {
        // JPEGs can't be transparent.
        let white = Rgba([255, 255, 255, 255]);
        let mut page = RgbaImage::from_pixel(picture.width(), picture.height(), white);
        image::imageops::overlay(&mut page, &picture.to_rgba8(), 0, 0);
        picture = page.into();
    }
    let mut jpeg = Vec::new();
    picture
        .to_rgb8()
        .write_with_encoder(JpegEncoder::new_with_quality(&mut jpeg, QUALITY))?;
    Ok(jpeg)
}

/// Keeps a picture that [`convert`] made, and returns its ID. Refer to it soon, or it is deleted.
pub async fn add(conn: &mut AsyncPgConnection, jpeg: &[u8]) -> QueryResult<Uuid> {
    diesel::insert_into(covers::table)
        .values(covers::jpeg.eq(jpeg))
        .returning(covers::id)
        .get_result(conn)
        .await
}

/// Gives an instance another cover, or none.
pub async fn set(
    conn: &mut AsyncPgConnection,
    instance_id: Uuid,
    cover_id: Option<Uuid>,
) -> QueryResult<()> {
    diesel::update(instances::table.find(instance_id))
        .set(instances::cover_id.eq(cover_id))
        .execute(conn)
        .await?;
    Ok(())
}

/// Gives a file's cover to its instance, unless that already has one. The `old` cover, from an
/// earlier version of the file, is replaced.
pub async fn use_from_file(
    conn: &mut AsyncPgConnection,
    file_id: Uuid,
    old: Option<Uuid>,
) -> QueryResult<()> {
    sql_query(
        "UPDATE instances SET cover_id = file.cover_id FROM digital_files AS file
        WHERE file.id = $1 AND file.cover_id IS NOT NULL AND instances.id = file.instance_id
            AND (instances.cover_id IS NULL OR instances.cover_id = $2)",
    )
    .bind::<sql_types::Uuid, _>(file_id)
    .bind::<sql_types::Nullable<sql_types::Uuid>, _>(old)
    .execute(conn)
    .await?;
    Ok(())
}

/// Deletes pictures that were replaced. New ones are left alone, as they may be about to be used.
pub async fn delete_unused(conn: &mut AsyncPgConnection) -> QueryResult<()> {
    sql_query(
        "DELETE FROM covers WHERE created_at < now() - make_interval(days => 1)
            AND NOT EXISTS (SELECT FROM instances WHERE cover_id = covers.id)
            AND NOT EXISTS (SELECT FROM digital_files WHERE cover_id = covers.id)",
    )
    .execute(conn)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use image::{ExtendedColorType, ImageEncoder, ImageFormat, Rgb, RgbImage};

    use super::*;

    fn encode(picture: &DynamicImage, format: ImageFormat) -> Vec<u8> {
        let mut file = Cursor::new(Vec::new());
        picture.write_to(&mut file, format).unwrap();
        file.into_inner()
    }

    fn read(jpeg: &[u8]) -> RgbImage {
        let picture = image::load_from_memory_with_format(jpeg, ImageFormat::Jpeg).unwrap();
        picture.into_rgb8()
    }

    #[test]
    fn large_pictures_are_shrunk_and_small_ones_are_not() {
        for (size, expected) in [
            ((1200, 1200), (600, 600)),
            ((1000, 3000), (300, 900)),
            ((601, 100), (601, 100)),
            // Too large in one direction only.
            ((500, 2000), (225, 900)),
            ((800, 880), (600, 660)),
            ((600, 900), (600, 900)),
            ((2000, 1000), (900, 450)),
            ((40, 60), (40, 60)),
        ] {
            let picture = DynamicImage::new_rgb8(size.0, size.1);
            let jpeg = convert_now(&encode(&picture, ImageFormat::Png)).unwrap();
            assert_eq!(read(&jpeg).dimensions(), expected, "{size:?}");
        }
    }

    #[test]
    fn transparent_parts_become_white() {
        let picture = RgbaImage::from_pixel(8, 8, Rgba([0, 0, 0, 0]));
        for format in [ImageFormat::Png, ImageFormat::Gif, ImageFormat::WebP] {
            let jpeg = convert_now(&encode(&picture.clone().into(), format)).unwrap();
            assert!(read(&jpeg).get_pixel(4, 4).0.iter().all(|c| *c > 250));
        }
    }

    #[test]
    fn photos_are_turned_upright() {
        // Red on the left, blue on the right.
        let photo = RgbImage::from_fn(1600, 800, |x, _| {
            Rgb(if x < 800 { [255, 0, 0] } else { [0, 0, 255] })
        });
        let mut file = Vec::new();
        let mut encoder = JpegEncoder::new(&mut file);
        // One Exif entry: orientation 6, which means a quarter turn clockwise.
        let exif = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
        encoder.set_exif_metadata(exif.to_vec()).unwrap();
        encoder
            .write_image(&photo, 1600, 800, ExtendedColorType::Rgb8)
            .unwrap();
        let upright = read(&convert_now(&file).unwrap());
        assert_eq!(upright.dimensions(), (450, 900));
        assert!(upright.get_pixel(200, 100).0[0] > 200);
        assert!(upright.get_pixel(200, 800).0[2] > 200);
    }

    #[test]
    fn bad_and_huge_pictures_are_errors() {
        assert!(convert_now(b"").is_err());
        assert!(convert_now(b"<svg/>").is_err());
        let huge = encode(&DynamicImage::new_luma8(10_001, 10_000), ImageFormat::Png);
        assert!(huge.len() < MAX_FILE);
        let error = convert_now(&huge).unwrap_err();
        assert_eq!(error.to_string(), "the picture is too large");
        let mut cut = encode(&DynamicImage::new_rgb8(50, 50), ImageFormat::Png);
        cut.truncate(60);
        assert!(convert_now(&cut).is_err());
    }
}
