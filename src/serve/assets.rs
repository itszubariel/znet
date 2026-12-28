use axum::http::{ header, StatusCode };
use axum::response::{ Html, IntoResponse, Response };

const INDEX: &str = include_str!("../../frontend/index.html");
const STYLE: &str = include_str!("../../frontend/style.css");
const SCRIPT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/znet_frontend.js"));
const WASM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/znet_frontend_bg.wasm"));

const NOT_BUILT: &str =
    "<h1>Dashboard not included in this build</h1>
<p>Run <code>wasm-pack build --target web --out-dir dist frontend/</code> and then rebuild znet.</p>";

fn asset(content_type: &'static str, body: &'static [u8]) -> Response {
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        body,
    ).into_response()
}

pub async fn index() -> Response {
    if SCRIPT.is_empty() || WASM.is_empty() {
        return (StatusCode::SERVICE_UNAVAILABLE, Html(NOT_BUILT)).into_response();
    }
    asset("text/html; charset=utf-8", INDEX.as_bytes())
}

pub async fn style() -> Response {
    asset("text/css; charset=utf-8", STYLE.as_bytes())
}

pub async fn script() -> Response {
    asset("text/javascript; charset=utf-8", SCRIPT)
}

pub async fn wasm() -> Response {
    asset("application/wasm", WASM)
}
