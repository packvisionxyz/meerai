use std::convert::Infallible;

use bytes::Bytes;
use http::{Response, StatusCode};
use http_body_util::BodyExt;
use http_body_util::StreamBody;
use hyper::body::Frame;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;

use super::respond::internal_error;
use super::{RespBody, json_error};
use meerai_protocol::ApiErrorCode;

pub(super) const SSE_KEEPALIVE_FRAME: &[u8] = b": keepalive\n\n";

pub(super) fn sse_response(
    rx: mpsc::Receiver<Result<Frame<Bytes>, Infallible>>,
    no_store_headers: bool,
    err_msg: &str,
) -> Response<RespBody> {
    let content_type = if no_store_headers {
        "text/event-stream; charset=utf-8"
    } else {
        "text/event-stream"
    };
    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(http::header::CONTENT_TYPE, content_type);
    if no_store_headers {
        builder = builder
            .header(http::header::CACHE_CONTROL, "no-store")
            .header("X-Accel-Buffering", "no");
    }
    let body = StreamBody::new(ReceiverStream::new(rx)).boxed();
    builder.body(body).unwrap_or_else(|_| {
        if no_store_headers {
            internal_error(err_msg)
        } else {
            json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiErrorCode::Internal,
                err_msg,
            )
        }
    })
}
