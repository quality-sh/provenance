//! Panic-free HTTP serving and `Date` header handling for local Axum servers.
//!
//! Hyper 1.x's HTTP/1 dispatcher unconditionally calls `httpdate::HttpDate` on
//! every connection poll, which panics when `CLOCK_REALTIME` is before
//! `1970-01-01T00:00:00Z` or at/after `10000-01-01T00:00:00Z`. When the wall
//! clock is within IMF-fixdate range we run `axum::serve` with an explicit
//! `Date` header; when the wall clock is skewed outside that range we fall back
//! to a bounded HTTP/1.1 responder with a clamped IMF-fixdate `Date` header so
//! requests succeed without worker panics.

use axum::{
    http::{header, HeaderValue, StatusCode},
    middleware,
    response::Response,
    Router,
};
use std::io::ErrorKind;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, TcpStream};

/// Last representable second before year 10000 (`9999-12-31T23:59:59Z`).
const MAX_IMF_FIXDATE_SECS: u64 = 253_402_300_799;

/// Safety margin below `MAX_IMF_FIXDATE_SECS` before switching to the fallback
/// HTTP/1.1 responder so a running Hyper server cannot tick into year 10000.
const HYPER_SAFE_MAX_SECS: u64 = MAX_IMF_FIXDATE_SECS - 3_600;

const MAX_REQUEST_HEAD_BYTES: usize = 8 * 1024;
const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

pub struct StaticResponse {
    pub status: StatusCode,
    pub content_type: &'static str,
    pub body: String,
}

pub async fn serve_with_clock_guard<F>(
    listener: TcpListener,
    router: Router,
    fallback: F,
) -> std::io::Result<()>
where
    F: Fn(&str) -> StaticResponse + Send + Sync + 'static,
{
    if clock_in_hyper_safe_range(SystemTime::now()) {
        axum::serve(listener, with_safe_date_header(router)).await
    } else {
        serve_skewed_clock_http1(listener, Arc::new(fallback)).await
    }
}

fn with_safe_date_header(router: Router) -> Router {
    router.layer(middleware::map_response(insert_safe_date_header))
}

fn clock_in_hyper_safe_range(time: SystemTime) -> bool {
    time.duration_since(UNIX_EPOCH)
        .is_ok_and(|duration| duration.as_secs() <= HYPER_SAFE_MAX_SECS)
}

async fn insert_safe_date_header(mut response: Response) -> Response {
    if !response.headers().contains_key(header::DATE) {
        let formatted = format_imf_fixdate(SystemTime::now());
        if let Ok(value) = HeaderValue::from_str(&formatted) {
            response.headers_mut().insert(header::DATE, value);
        }
    }
    response
}

async fn serve_skewed_clock_http1<F>(listener: TcpListener, fallback: Arc<F>) -> std::io::Result<()>
where
    F: Fn(&str) -> StaticResponse + Send + Sync + 'static,
{
    loop {
        let (stream, _) = listener.accept().await?;
        let handler = Arc::clone(&fallback);
        tokio::spawn(async move {
            let _ = handle_skewed_connection(&stream, handler.as_ref()).await;
        });
    }
}

async fn handle_skewed_connection<F>(stream: &TcpStream, fallback: &F) -> std::io::Result<()>
where
    F: Fn(&str) -> StaticResponse + Sync,
{
    let Some((method, path)) = read_request_line(stream).await? else {
        return Ok(());
    };
    let is_head = method == "HEAD";
    let response = if method == "GET" || is_head {
        fallback(&path)
    } else {
        StaticResponse {
            status: StatusCode::METHOD_NOT_ALLOWED,
            content_type: "text/plain; charset=utf-8",
            body: "Method Not Allowed\n".to_string(),
        }
    };
    let date = format_imf_fixdate(SystemTime::now());
    let reason = response.status.canonical_reason().unwrap_or("OK");
    let head = format!(
        "HTTP/1.1 {} {reason}\r\ncontent-type: {}\r\ncontent-length: {}\r\ndate: {date}\r\nconnection: close\r\n\r\n",
        response.status.as_u16(),
        response.content_type,
        response.body.len(),
    );
    write_all_nonblocking(stream, head.as_bytes()).await?;
    if !is_head {
        write_all_nonblocking(stream, response.body.as_bytes()).await?;
    }
    Ok(())
}

async fn read_request_line(stream: &TcpStream) -> std::io::Result<Option<(String, String)>> {
    let mut buffer = Vec::with_capacity(512);
    let mut chunk = [0_u8; 1024];
    while buffer.len() < MAX_REQUEST_HEAD_BYTES {
        stream.readable().await?;
        match stream.try_read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => {
                buffer.extend_from_slice(&chunk[..read]);
                if buffer.windows(4).any(|window| window == b"\r\n\r\n") {
                    break;
                }
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => {}
            Err(error) => return Err(error),
        }
    }
    if buffer.is_empty() {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&buffer);
    let Some(first_line) = text.lines().next() else {
        return Ok(None);
    };
    let mut parts = first_line.split_whitespace();
    let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
        return Ok(None);
    };
    let path = target.split_once('?').map_or(target, |(path, _)| path);
    Ok(Some((method.to_string(), path.to_string())))
}

async fn write_all_nonblocking(stream: &TcpStream, mut bytes: &[u8]) -> std::io::Result<()> {
    while !bytes.is_empty() {
        stream.writable().await?;
        match stream.try_write(bytes) {
            Ok(0) => {
                return Err(std::io::Error::new(
                    ErrorKind::WriteZero,
                    "failed to write HTTP response",
                ));
            }
            Ok(written) => bytes = &bytes[written..],
            Err(error) if error.kind() == ErrorKind::WouldBlock => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn format_imf_fixdate(time: SystemTime) -> String {
    let clamped_secs = time
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs().min(MAX_IMF_FIXDATE_SECS));
    format_unix_secs_imf_fixdate(clamped_secs)
}

#[allow(clippy::cast_possible_truncation)]
fn format_unix_secs_imf_fixdate(secs_since_epoch: u64) -> String {
    let days = secs_since_epoch / 86_400;
    let secs_of_day = secs_since_epoch % 86_400;
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;

    // 1970-01-01 was a Thursday (index 4).
    let weekday = WEEKDAYS[((days + 4) % 7) as usize];

    // Howard Hinnant's civil-from-days conversion from Unix day count.
    let shifted = days + 719_468;
    let era = shifted / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year_base = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let march_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * march_month + 2) / 5 + 1;
    let month = if march_month < 10 {
        march_month + 3
    } else {
        march_month - 9
    };
    let year = if month <= 2 { year_base + 1 } else { year_base };
    let month_name = MONTHS[(month - 1) as usize];

    format!("{weekday}, {day:02} {month_name} {year:04} {hour:02}:{minute:02}:{second:02} GMT")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn clamps_pre_epoch_and_y10k_timestamps_to_valid_imf_fixdate() {
        let pre_epoch = UNIX_EPOCH - Duration::from_secs(86_400);
        assert!(!clock_in_hyper_safe_range(pre_epoch));
        assert_eq!(
            format_imf_fixdate(pre_epoch),
            "Thu, 01 Jan 1970 00:00:00 GMT"
        );

        let y10k = UNIX_EPOCH + Duration::from_secs(253_402_300_800);
        assert!(!clock_in_hyper_safe_range(y10k));
        assert_eq!(format_imf_fixdate(y10k), "Fri, 31 Dec 9999 23:59:59 GMT");
    }

    #[test]
    fn formats_known_unix_timestamps_as_imf_fixdate() {
        assert_eq!(
            format_unix_secs_imf_fixdate(784_111_777),
            "Sun, 06 Nov 1994 08:49:37 GMT"
        );
        assert_eq!(
            format_unix_secs_imf_fixdate(1_709_210_096),
            "Thu, 29 Feb 2024 12:34:56 GMT"
        );
    }
}
