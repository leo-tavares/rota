use std::{
    io,
    pin::Pin,
    task::{Context, Poll},
    time::Instant,
};

use http_body_util::BodyExt;
use hyper::{
    HeaderMap, Method, Response,
    body::{Body, Bytes, Frame, Incoming, SizeHint},
    header::{self, HeaderValue},
};
use tokio::{
    fs::File,
    io::{AsyncRead, ReadBuf},
};

use crate::request::Payload;

use super::{Error, PREVIEW_LIMIT, Reply, message};

pub(super) fn frame_upload(
    headers: &mut HeaderMap,
    method: &Method,
    size: u64,
    has_body: bool,
) -> Result<(), Error> {
    let expected = size.to_string();
    let mut lengths = headers.get_all(header::CONTENT_LENGTH).iter();
    match lengths.next() {
        Some(length) if length.as_bytes() != expected.as_bytes() || lengths.next().is_some() => {
            Err(message("Content-Length must match the request body size."))
        }
        None if has_body || matches!(*method, Method::POST | Method::PUT | Method::PATCH) => {
            headers.insert(
                header::CONTENT_LENGTH,
                HeaderValue::from_str(&expected).unwrap(),
            );
            Ok(())
        }
        _ => Ok(()),
    }
}

pub(super) async fn read_reply(
    mut response: Response<Incoming>,
    start: Instant,
) -> Result<Reply, Error> {
    let status = response.status();
    let reason = response
        .extensions()
        .get::<hyper::ext::ReasonPhrase>()
        .map(|phrase| {
            phrase
                .as_bytes()
                .iter()
                .map(|&byte| char::from(byte))
                .collect()
        })
        .unwrap_or_else(|| status.canonical_reason().unwrap_or_default().into());
    let mut data = Vec::new();
    let body = response.body_mut();
    while let Some(frame) = body.frame().await {
        if let Ok(chunk) = frame?.into_data() {
            let remaining = PREVIEW_LIMIT + 1 - data.len();
            data.extend_from_slice(&chunk[..chunk.len().min(remaining)]);
            if data.len() > PREVIEW_LIMIT {
                break;
            }
        }
    }
    let truncated = data.len() > PREVIEW_LIMIT;
    data.truncate(PREVIEW_LIMIT);
    let headers = response
        .headers()
        .iter()
        .map(|(name, value)| {
            (
                name.to_string(),
                value
                    .as_bytes()
                    .iter()
                    .map(|&byte| char::from(byte))
                    .collect(),
            )
        })
        .collect();
    Ok(Reply {
        status: status.as_u16(),
        reason,
        headers,
        data,
        elapsed: start.elapsed(),
        truncated,
    })
}

pub(super) enum Upload {
    None,
    Bytes(Bytes),
    File { file: File, remaining: u64 },
}

impl Upload {
    pub(super) async fn open(payload: Payload) -> Result<Self, Error> {
        Ok(match payload {
            Payload::None => Self::None,
            Payload::Bytes(content) => Self::Bytes(content.into()),
            Payload::File(path) => {
                let file = File::open(path).await?;
                let metadata = file.metadata().await?;
                if !metadata.is_file() {
                    return Err(message("Select a local file for the request body."));
                }
                Self::File {
                    file,
                    remaining: metadata.len(),
                }
            }
        })
    }
}

impl Body for Upload {
    type Data = Bytes;
    type Error = io::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        match &mut *self {
            Self::None => Poll::Ready(None),
            Self::Bytes(bytes) => {
                Poll::Ready((!bytes.is_empty()).then(|| Ok(Frame::data(std::mem::take(bytes)))))
            }
            Self::File { remaining: 0, .. } => Poll::Ready(None),
            Self::File { file, remaining } => {
                let mut chunk = [0; 32768];
                let size = (*remaining).min(chunk.len() as u64) as usize;
                let mut read = ReadBuf::new(&mut chunk[..size]);
                match Pin::new(file).poll_read(cx, &mut read) {
                    Poll::Pending => Poll::Pending,
                    Poll::Ready(Err(error)) => Poll::Ready(Some(Err(error))),
                    Poll::Ready(Ok(())) if read.filled().is_empty() => {
                        Poll::Ready(Some(Err(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "The upload file changed while it was being sent.",
                        ))))
                    }
                    Poll::Ready(Ok(())) => {
                        *remaining -= read.filled().len() as u64;
                        Poll::Ready(Some(Ok(Frame::data(Bytes::copy_from_slice(read.filled())))))
                    }
                }
            }
        }
    }

    fn is_end_stream(&self) -> bool {
        self.size_hint().exact() == Some(0)
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact(match self {
            Self::None => 0,
            Self::Bytes(bytes) => bytes.len() as u64,
            Self::File { remaining, .. } => *remaining,
        })
    }
}
