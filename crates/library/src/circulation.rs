//! Lends copies, takes them back, and sets them aside for people who are waiting.
//!
//! Every change locks the instance first, so that two of them can't use the same copy. Call these
//! functions in a transaction.

use diesel::{
    dsl::{exists, not},
    prelude::*,
    result::{DatabaseErrorKind, Error},
};
use diesel_async::{AsyncConnection, AsyncPgConnection, RunQueryDsl};
use time::{Date, Duration, OffsetDateTime};
use uuid::Uuid;

use crate::{
    AppError, Config,
    schema::{holds, instances, items, loans, users, works},
};

pub const STATUSES: &[(&str, &str)] = &[
    ("available", "available"),
    ("reference", "for use here only"),
    ("repair", "being repaired"),
    ("missing", "missing"),
    ("withdrawn", "withdrawn"),
];

#[derive(Debug, Clone, Queryable, Selectable)]
#[diesel(table_name = items, check_for_backend(diesel::pg::Pg))]
pub struct Item {
    pub id: Uuid,
    pub instance_id: Uuid,
    pub barcode: String,
    pub call_number: String,
    pub location: String,
    pub status: String,
}

/// What can be changed about an item.
#[derive(Debug, Insertable, AsChangeset)]
#[diesel(table_name = items)]
pub struct ItemDetails {
    pub barcode: String,
    pub call_number: String,
    pub location: String,
    pub status: String,
}

/// What happens to a copy that was returned.
#[derive(Debug, PartialEq, Eq)]
pub struct Returned {
    pub title: String,
    /// The person to set it aside for
    pub waiting: Option<String>,
}

pub fn today() -> Date {
    OffsetDateTime::now_utc().date()
}

fn days(count: u16) -> Duration {
    Duration::days(count.into())
}

fn refuse<T>(message: impl Into<String>) -> Result<T, AppError> {
    Err(AppError::Conflict(message.into()))
}

pub async fn add_item(
    conn: &mut AsyncPgConnection,
    config: &Config,
    instance_id: Uuid,
    details: &ItemDetails,
    today: Date,
) -> Result<Uuid, AppError> {
    lock(conn, instance_id).await?;
    check(details)?;
    let id = diesel::insert_into(items::table)
        .values((items::instance_id.eq(instance_id), details))
        .returning(items::id)
        .get_result(conn)
        .await
        .map_err(|e| barcode_taken(e, details))?;
    allocate(conn, config, instance_id, today).await?;
    Ok(id)
}

pub async fn change_item(
    conn: &mut AsyncPgConnection,
    config: &Config,
    id: Uuid,
    details: &ItemDetails,
    today: Date,
) -> Result<Uuid, AppError> {
    let item = lock_item(conn, id).await?;
    check(details)?;
    if details.status != item.status && open_loan(conn, id).await?.is_some() {
        return refuse("This copy is on loan. Return it before changing its status.");
    }
    diesel::update(items::table.find(id))
        .set(details)
        .execute(conn)
        .await
        .map_err(|e| barcode_taken(e, details))?;
    if details.status != "available" {
        release(conn, id).await?;
    }
    allocate(conn, config, item.instance_id, today).await?;
    Ok(item.instance_id)
}

/// Deletes a copy and its past loans. Returns its instance's ID.
pub async fn delete_item(
    conn: &mut AsyncPgConnection,
    config: &Config,
    id: Uuid,
    today: Date,
) -> Result<Uuid, AppError> {
    let item = lock_item(conn, id).await?;
    if open_loan(conn, id).await?.is_some() {
        return refuse("This copy is on loan. Return it before deleting it.");
    }
    release(conn, id).await?;
    diesel::delete(loans::table.filter(loans::item_id.eq(id)))
        .execute(conn)
        .await?;
    diesel::delete(items::table.find(id)).execute(conn).await?;
    // Whoever it was set aside for may be able to have another copy.
    allocate(conn, config, item.instance_id, today).await?;
    Ok(item.instance_id)
}

fn check(details: &ItemDetails) -> Result<(), AppError> {
    if details.barcode.is_empty() {
        return Err(AppError::Validation("Enter a barcode.".to_owned()));
    }
    if !STATUSES.iter().any(|(code, _)| *code == details.status) {
        return Err(AppError::Validation("Choose a status.".to_owned()));
    }
    Ok(())
}

fn barcode_taken(error: Error, details: &ItemDetails) -> AppError {
    match error {
        Error::DatabaseError(DatabaseErrorKind::UniqueViolation, _) => AppError::Validation(
            format!("Another copy already has the barcode {}.", details.barcode),
        ),
        error => error.into(),
    }
}

/// Returns the date the copy is due.
pub async fn lend(
    conn: &mut AsyncPgConnection,
    config: &Config,
    barcode: &str,
    user_id: Uuid,
    today: Date,
) -> Result<Date, AppError> {
    let item = lock_barcode(conn, barcode).await?;
    if item.status != "available" {
        return refuse(format!(
            "This copy is {}, so it can't be lent.",
            describe(&item.status)
        ));
    }
    if open_loan(conn, item.id).await?.is_some() {
        return refuse("This copy is already on loan. Return it first.");
    }
    // Afterwards, nobody is waiting unless every other copy is taken.
    allocate(conn, config, item.instance_id, today).await?;
    let held_for: Option<(Uuid, String)> = holds::table
        .inner_join(users::table)
        .filter(holds::item_id.eq(item.id))
        .select((users::id, users::name))
        .first(conn)
        .await
        .optional()?;
    if let Some((id, name)) = held_for
        && id != user_id
    {
        return refuse(format!("This copy is set aside for {name}."));
    }
    diesel::delete(
        holds::table
            .filter(holds::instance_id.eq(item.instance_id))
            .filter(holds::user_id.eq(user_id)),
    )
    .execute(conn)
    .await?;
    let due = today + days(config.loan_days);
    diesel::insert_into(loans::table)
        .values((
            loans::item_id.eq(item.id),
            loans::user_id.eq(user_id),
            loans::lent_on.eq(today),
            loans::due_on.eq(due),
        ))
        .execute(conn)
        .await
        .map_err(|error| match error {
            Error::DatabaseError(DatabaseErrorKind::ForeignKeyViolation, _) => {
                AppError::Validation("Choose a member.".to_owned())
            }
            error => error.into(),
        })?;
    // Their hold may have been for a different copy, which someone else can now have.
    allocate(conn, config, item.instance_id, today).await?;
    Ok(due)
}

pub async fn give_back(
    conn: &mut AsyncPgConnection,
    config: &Config,
    barcode: &str,
    today: Date,
) -> Result<Returned, AppError> {
    let item = lock_barcode(conn, barcode).await?;
    let Some(loan_id) = open_loan(conn, item.id).await? else {
        return refuse("This copy isn't on loan.");
    };
    diesel::update(loans::table.find(loan_id))
        .set(loans::returned_on.eq(today))
        .execute(conn)
        .await?;
    allocate(conn, config, item.instance_id, today).await?;
    let title = instances::table
        .inner_join(works::table)
        .filter(instances::id.eq(item.instance_id))
        .select(works::full_title)
        .first(conn)
        .await?;
    let waiting = holds::table
        .inner_join(users::table)
        .filter(holds::item_id.eq(item.id))
        .select(users::name)
        .first(conn)
        .await
        .optional()?;
    Ok(Returned { title, waiting })
}

/// Members can only renew their own loans. Returns the new due date.
pub async fn renew(
    conn: &mut AsyncPgConnection,
    config: &Config,
    loan_id: Uuid,
    user_id: Uuid,
    today: Date,
) -> Result<Date, AppError> {
    let item_id: Uuid = loans::table
        .find(loan_id)
        .filter(loans::user_id.eq(user_id))
        .select(loans::item_id)
        .first(conn)
        .await
        .optional()?
        .ok_or(AppError::NotFound)?;
    let item = lock_item(conn, item_id).await?;
    // Only now, because it may have changed before the lock.
    let (due, renewals, returned): (Date, i32, Option<Date>) = loans::table
        .find(loan_id)
        .select((loans::due_on, loans::renewals, loans::returned_on))
        .first(conn)
        .await?;
    if returned.is_some() {
        return refuse("This loan has already ended.");
    }
    if renewals >= config.max_renewals.into() {
        return refuse("This loan can't be renewed again.");
    }
    allocate(conn, config, item.instance_id, today).await?;
    let waiting: bool = diesel::select(exists(
        holds::table
            .filter(holds::instance_id.eq(item.instance_id))
            .filter(holds::item_id.is_null()),
    ))
    .get_result(conn)
    .await?;
    if waiting {
        return refuse("Someone else is waiting for this, so the loan can't be renewed.");
    }
    let due = due.max(today + days(config.loan_days));
    diesel::update(loans::table.find(loan_id))
        .set((loans::due_on.eq(due), loans::renewals.eq(renewals + 1)))
        .execute(conn)
        .await?;
    Ok(due)
}

pub async fn place_hold(
    conn: &mut AsyncPgConnection,
    config: &Config,
    instance_id: Uuid,
    user_id: Uuid,
    today: Date,
) -> Result<(), AppError> {
    lock(conn, instance_id).await?;
    let can_be_lent: bool = diesel::select(exists(
        items::table
            .filter(items::instance_id.eq(instance_id))
            .filter(items::status.eq("available")),
    ))
    .get_result(conn)
    .await?;
    if !can_be_lent {
        return refuse("There are no copies that can be lent.");
    }
    let has_it: bool = diesel::select(exists(
        loans::table
            .inner_join(items::table)
            .filter(items::instance_id.eq(instance_id))
            .filter(loans::user_id.eq(user_id))
            .filter(loans::returned_on.is_null()),
    ))
    .get_result(conn)
    .await?;
    if has_it {
        return refuse("You already have a copy on loan.");
    }
    diesel::insert_into(holds::table)
        .values((
            holds::instance_id.eq(instance_id),
            holds::user_id.eq(user_id),
        ))
        .on_conflict_do_nothing()
        .execute(conn)
        .await?;
    allocate(conn, config, instance_id, today).await
}

/// Members can only cancel their own holds.
pub async fn cancel_hold(
    conn: &mut AsyncPgConnection,
    config: &Config,
    hold_id: Uuid,
    user_id: Uuid,
    today: Date,
) -> Result<(), AppError> {
    let hold = holds::table.find(hold_id);
    let instance_id = hold
        .filter(holds::user_id.eq(user_id))
        .select(holds::instance_id)
        .first(conn)
        .await
        .optional()?
        .ok_or(AppError::NotFound)?;
    lock(conn, instance_id).await?;
    diesel::delete(hold).execute(conn).await?;
    allocate(conn, config, instance_id, today).await
}

/// Passes on copies that nobody picked up in time.
pub async fn expire_holds(
    conn: &mut AsyncPgConnection,
    config: &Config,
    today: Date,
) -> Result<(), AppError> {
    let instance_ids: Vec<Uuid> = holds::table
        .filter(holds::pickup_by.lt(today))
        .select(holds::instance_id)
        .distinct()
        .load(conn)
        .await?;
    for id in instance_ids {
        conn.transaction(async |conn| {
            lock(conn, id).await?;
            allocate(conn, config, id, today).await
        })
        .await?;
    }
    Ok(())
}

/// Sets free copies aside for whoever has waited longest.
async fn allocate(
    conn: &mut AsyncPgConnection,
    config: &Config,
    instance_id: Uuid,
    today: Date,
) -> Result<(), AppError> {
    diesel::delete(
        holds::table
            .filter(holds::instance_id.eq(instance_id))
            .filter(holds::pickup_by.lt(today)),
    )
    .execute(conn)
    .await?;
    let waiting: Vec<Uuid> = holds::table
        .filter(holds::instance_id.eq(instance_id))
        .filter(holds::item_id.is_null())
        .order((holds::created_at, holds::id))
        .select(holds::id)
        .load(conn)
        .await?;
    let free: Vec<Uuid> = items::table
        .filter(items::instance_id.eq(instance_id))
        .filter(items::status.eq("available"))
        .filter(not(exists(
            loans::table
                .filter(loans::item_id.eq(items::id))
                .filter(loans::returned_on.is_null()),
        )))
        .filter(not(exists(
            holds::table.filter(holds::item_id.eq(items::id.nullable())),
        )))
        .order((items::created_at, items::id))
        .select(items::id)
        .load(conn)
        .await?;
    for (hold_id, item_id) in waiting.into_iter().zip(free) {
        diesel::update(holds::table.find(hold_id))
            .set((
                holds::item_id.eq(item_id),
                holds::pickup_by.eq(today + days(config.pickup_days)),
            ))
            .execute(conn)
            .await?;
    }
    Ok(())
}

/// Makes whoever the copy was set aside for wait again.
async fn release(conn: &mut AsyncPgConnection, item_id: Uuid) -> Result<(), AppError> {
    diesel::update(holds::table.filter(holds::item_id.eq(item_id)))
        .set((
            holds::item_id.eq(None::<Uuid>),
            holds::pickup_by.eq(None::<Date>),
        ))
        .execute(conn)
        .await?;
    Ok(())
}

async fn open_loan(conn: &mut AsyncPgConnection, item_id: Uuid) -> Result<Option<Uuid>, AppError> {
    Ok(loans::table
        .filter(loans::item_id.eq(item_id))
        .filter(loans::returned_on.is_null())
        .select(loans::id)
        .first(conn)
        .await
        .optional()?)
}

async fn lock(conn: &mut AsyncPgConnection, instance_id: Uuid) -> Result<(), AppError> {
    instances::table
        .find(instance_id)
        .select(instances::id)
        .for_update()
        .first::<Uuid>(conn)
        .await
        .optional()?
        .ok_or(AppError::NotFound)?;
    Ok(())
}

async fn lock_barcode(conn: &mut AsyncPgConnection, barcode: &str) -> Result<Item, AppError> {
    let id = items::table
        .filter(items::barcode.eq(barcode))
        .select(items::id)
        .first(conn)
        .await
        .optional()?
        .ok_or_else(|| AppError::Validation("No copy has this barcode.".to_owned()))?;
    lock_item(conn, id).await
}

/// Finds an item, and locks its instance.
async fn lock_item(conn: &mut AsyncPgConnection, id: Uuid) -> Result<Item, AppError> {
    let instance_id = items::table
        .find(id)
        .select(items::instance_id)
        .first(conn)
        .await
        .optional()?
        .ok_or(AppError::NotFound)?;
    lock(conn, instance_id).await?;
    // Only now, because it may have changed or been deleted before the lock.
    items::table
        .find(id)
        .select(Item::as_select())
        .first(conn)
        .await
        .optional()?
        .ok_or(AppError::NotFound)
}

pub fn describe(status: &str) -> &str {
    crate::catalogue::record::label(STATUSES, status)
}
