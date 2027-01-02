//! The internet, as far as the app is concerned: answers that tests set, and a list of what was asked.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use app::{Config, sources::Endpoints};
use axum::{
    Router,
    body::{Body, Bytes},
    extract::{Request, State},
    http::Response,
};
use url::Url;

#[derive(Clone, Default)]
pub struct Answer {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Bytes,
    pub delay: Duration,
}

type Answers = Arc<Mutex<(HashMap<String, Answer>, Vec<String>)>>;

#[derive(Clone)]
pub struct Web {
    answers: Answers,
    pub url: Url,
}

impl Web {
    pub async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap())
            .parse()
            .unwrap();
        let web = Self {
            answers: Arc::default(),
            url,
        };
        let app = Router::new()
            .fallback(answer)
            .with_state(std::sync::Arc::clone(&web.answers));
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        web
    }

    /// Lets the app ask this for everything.
    pub fn attach(&self, config: &mut Config) {
        let at = |path: &str| self.url.join(path).unwrap();
        config.endpoints = Endpoints {
            openlibrary: at("/"),
            lc: at("/"),
            lc_catalog: at("/"),
            lc_collections: at("/"),
            wikidata: at("/"),
            interval: Some(Duration::ZERO),
        };
        config.acquisition.gutenberg_catalog = at("/catalog.tar.bz2");
        config.acquisition.gutenberg_mirror = Some(at("/mirror/"));
        config.acquisition.sources = vec!["gutenberg".to_owned()];
        config.processor.program = Some(env!("CARGO_BIN_EXE_server").into());
    }

    /// Answers a path, with or without its query.
    pub fn set(&self, path: &str, status: u16, media_type: &str, body: impl Into<Bytes>) {
        let answer = Answer {
            status,
            headers: vec![("content-type", media_type.to_owned())],
            body: body.into(),
            delay: Duration::ZERO,
        };
        self.set_answer(path, answer);
    }

    pub fn set_answer(&self, path: &str, answer: Answer) {
        self.answers
            .lock()
            .unwrap()
            .0
            .insert(path.to_owned(), answer);
    }

    pub fn redirect(&self, path: &str, to: &str) {
        self.set_answer(
            path,
            Answer {
                status: 302,
                headers: vec![("location", to.to_owned())],
                ..Answer::default()
            },
        );
    }

    pub fn log(&self) -> Vec<String> {
        self.answers.lock().unwrap().1.clone()
    }

    pub fn clear_log(&self) {
        self.answers.lock().unwrap().1.clear();
    }
}

async fn answer(State(answers): State<Answers>, request: Request) -> Response<Body> {
    let uri = request.uri();
    let full = uri.path_and_query().unwrap().to_string();
    let answer = {
        let mut answers = answers.lock().unwrap();
        answers.1.push(full.clone());
        answers
            .0
            .get(&full)
            .or_else(|| answers.0.get(uri.path()))
            .cloned()
    };
    let answer = answer.unwrap_or(Answer {
        status: 404,
        ..Answer::default()
    });
    tokio::time::sleep(answer.delay).await;
    let mut response = Response::builder().status(answer.status);
    for (name, value) in &answer.headers {
        response = response.header(*name, value);
    }
    response.body(answer.body.into()).unwrap()
}
