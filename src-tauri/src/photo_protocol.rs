//! `http://photo.localhost/tile/12`: images for `<img>`, by id only.

use potoa_core::{AppResult, ErrorCode};
use tauri::{
    Manager, Runtime, UriSchemeContext, UriSchemeResponder,
    http::{Request, Response, StatusCode, header},
};

use crate::backend::Backend;

pub fn answer<R: Runtime>(
    context: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let app = context.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let result = request
            .uri()
            .path()
            .trim_start_matches('/')
            .parse()
            .and_then(|picture| app.state::<Backend>().engine()?.get_picture(picture));
        responder.respond(response(result));
    });
}

fn response(result: AppResult<Vec<u8>>) -> Response<Vec<u8>> {
    let (status, body) = match result {
        Ok(jpeg) => (StatusCode::OK, jpeg),
        Err(error) => match error.code {
            ErrorCode::InvalidInput => (StatusCode::BAD_REQUEST, Vec::new()),
            ErrorCode::NotFound | ErrorCode::FileMissing => (StatusCode::NOT_FOUND, Vec::new()),
            ErrorCode::Cancelled => (StatusCode::SERVICE_UNAVAILABLE, Vec::new()),
            ErrorCode::NotImplemented => (StatusCode::NOT_IMPLEMENTED, Vec::new()),
            _ => (StatusCode::INTERNAL_SERVER_ERROR, Vec::new()),
        },
    };
    let mut response = Response::new(body);
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static("image/jpeg"),
    );
    // Photos must not end up in the browser's own cache on disk.
    headers.insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    response
}
