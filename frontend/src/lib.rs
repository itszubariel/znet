use std::cell::RefCell;
use std::rc::Rc;

use chrono::{ DateTime, Local, Utc };
use futures_util::StreamExt;
use gloo_net::websocket::{ futures::WebSocket, Message };
use gloo_timers::future::TimeoutFuture;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{ CanvasRenderingContext2d, HtmlCanvasElement };
use yew::prelude::*;

use znet_types::{ Device, DeviceEvent, ServerMessage };

const NODE_COLOR: &str = "#3fb950";
const SELF_COLOR: &str = "#58a6ff";
const EDGE_COLOR: &str = "#30363d";
const TEXT_COLOR: &str = "#c5cdd9";
const MARGIN: f64 = 40.0;
const MAX_EVENTS: usize = 200;
const RECONNECT_MS: u32 = 2000;

type FrameCallback = Closure<dyn FnMut()>;

struct GraphNode {
    mac: String,
    label: String,
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    a: f64,
    ta: f64,
    r: f64,
    removed: bool,
}

struct GraphState {
    w: f64,
    h: f64,
    self_x: f64,
    self_y: f64,
    self_r: f64,
    nodes: Vec<GraphNode>,
}

impl GraphState {
    fn new() -> Self {
        Self {
            w: 800.0,
            h: 600.0,
            self_x: 400.0,
            self_y: 300.0,
            self_r: 10.0,
            nodes: Vec::new(),
        }
    }

    fn sync(&mut self, devices: &[Device]) {
        for n in &mut self.nodes {
            if !devices.iter().any(|d| d.mac == n.mac) {
                n.ta = 0.0;
                n.removed = true;
            }
        }
        for device in devices {
            self.add_or_update(device);
        }
    }

    fn add_or_update(&mut self, device: &Device) {
        let label = if device.hostname != "Unknown" { &device.hostname } else { &device.ip };
        if let Some(n) = self.nodes.iter_mut().find(|n| n.mac == device.mac) {
            n.label = label.clone();
            n.ta = 1.0;
            n.removed = false;
            return;
        }
        let angle = js_sys::Math::random() * std::f64::consts::PI * 2.0;
        let speed = 1.0 + js_sys::Math::random() * 2.0;
        self.nodes.push(GraphNode {
            mac: device.mac.clone(),
            label: label.clone(),
            x: self.w / 2.0 + (js_sys::Math::random() - 0.5) * 200.0,
            y: self.h / 2.0 + (js_sys::Math::random() - 0.5) * 200.0,
            vx: angle.cos() * speed,
            vy: angle.sin() * speed,
            a: 0.0,
            ta: 1.0,
            r: 6.0,
            removed: false,
        });
    }

    fn tick(&mut self) {
        self.self_x = self.w / 2.0;
        self.self_y = self.h / 2.0;
        for i in 0..self.nodes.len() {
            if self.nodes[i].removed && self.nodes[i].a < 0.01 {
                continue;
            }
            let dx = self.nodes[i].x - self.self_x;
            let dy = self.nodes[i].y - self.self_y;
            self.nodes[i].vx -= dx * 0.003;
            self.nodes[i].vy -= dy * 0.003;
            self.nodes[i].vx += (js_sys::Math::random() - 0.5) * 0.15;
            self.nodes[i].vy += (js_sys::Math::random() - 0.5) * 0.15;
            let n_count = self.nodes.len();
            for j in 0..n_count {
                if i == j || self.nodes[j].removed {
                    continue;
                }
                let ox = self.nodes[i].x - self.nodes[j].x;
                let oy = self.nodes[i].y - self.nodes[j].y;
                let od = (ox * ox + oy * oy).sqrt().max(1.0);
                if od < 120.0 {
                    let push = (120.0 - od) * 0.01;
                    self.nodes[i].vx += (ox / od) * push;
                    self.nodes[i].vy += (oy / od) * push;
                }
            }
            self.nodes[i].vx *= 0.94;
            self.nodes[i].vy *= 0.94;
            self.nodes[i].x += self.nodes[i].vx;
            self.nodes[i].y += self.nodes[i].vy;
            self.nodes[i].x = self.nodes[i].x.clamp(MARGIN, (self.w - MARGIN).max(MARGIN));
            self.nodes[i].y = self.nodes[i].y.clamp(MARGIN, (self.h - MARGIN).max(MARGIN));
            self.nodes[i].a += (self.nodes[i].ta - self.nodes[i].a) * 0.08;
        }
        self.nodes.retain(|n| !(n.removed && n.a < 0.01));
    }

    fn draw(&self, ctx: &CanvasRenderingContext2d) {
        ctx.set_global_alpha(1.0);
        ctx.clear_rect(0.0, 0.0, self.w, self.h);

        ctx.set_stroke_style_str(EDGE_COLOR);
        ctx.set_line_width(1.0);
        for n in &self.nodes {
            if n.a < 0.01 {
                continue;
            }
            ctx.set_global_alpha(n.a.min(1.0) * 0.6);
            ctx.begin_path();
            ctx.move_to(self.self_x, self.self_y);
            ctx.line_to(n.x, n.y);
            ctx.stroke();
        }

        ctx.set_global_alpha(1.0);
        ctx.begin_path();
        ctx.arc(self.self_x, self.self_y, self.self_r, 0.0, std::f64::consts::PI * 2.0).unwrap();
        ctx.set_fill_style_str(SELF_COLOR);
        ctx.fill();
        ctx.set_fill_style_str(TEXT_COLOR);
        ctx.set_font("10px monospace");
        ctx.set_text_align("center");
        ctx.fill_text("this machine", self.self_x, self.self_y + self.self_r + 14.0).unwrap();

        for n in &self.nodes {
            if n.a < 0.01 {
                continue;
            }
            ctx.set_global_alpha(n.a);
            ctx.begin_path();
            ctx.arc(n.x, n.y, n.r, 0.0, std::f64::consts::PI * 2.0).unwrap();
            ctx.set_fill_style_str(NODE_COLOR);
            ctx.fill();
            ctx.set_fill_style_str(TEXT_COLOR);
            ctx.set_font("10px monospace");
            ctx.set_text_align("center");
            ctx.fill_text(&n.label, n.x, n.y + n.r + 14.0).unwrap();
        }

        ctx.set_global_alpha(1.0);
        let count = self.nodes
            .iter()
            .filter(|n| n.a > 0.3)
            .count();
        let count_text = format!("{} device(s)", count);
        ctx.set_fill_style_str(TEXT_COLOR);
        ctx.set_font("11px monospace");
        ctx.set_text_align("left");
        ctx.fill_text(&count_text, 16.0, self.h - 16.0).unwrap();
    }
}

#[derive(Default, Clone, PartialEq)]
struct Dashboard {
    connected: bool,
    devices: Vec<Device>,
    events: Vec<DeviceEvent>,
    error: Option<String>,
}

enum Action {
    Received(ServerMessage),
    Disconnected,
}

impl Reducible for Dashboard {
    type Action = Action;

    fn reduce(self: Rc<Self>, action: Action) -> Rc<Self> {
        let mut next = (*self).clone();
        match action {
            Action::Received(ServerMessage::Snapshot { devices, events, error }) => {
                next = Dashboard { connected: true, devices, events, error };
            }
            Action::Received(ServerMessage::Devices { devices }) => {
                next.devices = devices;
                next.error = None;
            }
            Action::Received(ServerMessage::Event { event }) => {
                next.events.insert(0, event);
                next.events.truncate(MAX_EVENTS);
            }
            Action::Received(ServerMessage::Error { message }) => {
                next.error = Some(message);
            }
            Action::Disconnected => {
                next.connected = false;
            }
        }
        Rc::new(next)
    }
}

fn websocket_url() -> String {
    let location = web_sys::window().unwrap().location();
    let secure = location.protocol().is_ok_and(|p| p == "https:");
    let scheme = if secure { "wss" } else { "ws" };
    format!("{}://{}/ws", scheme, location.host().unwrap())
}

async fn receive_updates(
    graph: Rc<RefCell<GraphState>>,
    state: UseReducerDispatcher<Dashboard>
) {
    let url = websocket_url();
    loop {
        if let Ok(mut socket) = WebSocket::open(&url) {
            while let Some(Ok(message)) = socket.next().await {
                let Message::Text(text) = message else {
                    continue;
                };
                let Ok(update) = serde_json::from_str::<ServerMessage>(&text) else {
                    continue;
                };
                if
                    let ServerMessage::Snapshot { devices, .. } | ServerMessage::Devices { devices } =
                        &update
                {
                    graph.borrow_mut().sync(devices);
                }
                state.dispatch(Action::Received(update));
            }
        }
        state.dispatch(Action::Disconnected);
        TimeoutFuture::new(RECONNECT_MS).await;
    }
}

fn fit_canvas(canvas: &HtmlCanvasElement, ctx: &CanvasRenderingContext2d, graph: &mut GraphState) {
    let dpr = web_sys::window().unwrap().device_pixel_ratio();
    let w = canvas.client_width() as f64;
    let h = canvas.client_height() as f64;
    let pixel_w = (w * dpr) as u32;
    let pixel_h = (h * dpr) as u32;
    if canvas.width() != pixel_w || canvas.height() != pixel_h {
        canvas.set_width(pixel_w);
        canvas.set_height(pixel_h);
    }
    ctx.set_transform(dpr, 0.0, 0.0, dpr, 0.0, 0.0).unwrap();
    graph.w = w;
    graph.h = h;
}

fn request_frame(callback: &FrameCallback) {
    web_sys::window()
        .unwrap()
        .request_animation_frame(callback.as_ref().unchecked_ref())
        .unwrap();
}

fn animate(canvas: HtmlCanvasElement, graph: Rc<RefCell<GraphState>>) {
    let ctx: CanvasRenderingContext2d = canvas
        .get_context("2d")
        .unwrap()
        .unwrap()
        .unchecked_into();
    let frame: Rc<RefCell<Option<FrameCallback>>> = Rc::new(RefCell::new(None));
    let next_frame = frame.clone();
    let draw_frame = FrameCallback::new(move || {
        {
            let mut g = graph.borrow_mut();
            fit_canvas(&canvas, &ctx, &mut g);
            g.tick();
            g.draw(&ctx);
        }
        if let Some(callback) = next_frame.borrow().as_ref() {
            request_frame(callback);
        }
    });
    request_frame(&draw_frame);
    *frame.borrow_mut() = Some(draw_frame);
}

fn format_time(timestamp: DateTime<Utc>) -> String {
    let local = timestamp.with_timezone(&Local);
    let format = if local.date_naive() == Local::now().date_naive() {
        "%H:%M:%S"
    } else {
        "%b %d %H:%M"
    };
    local.format(format).to_string()
}

fn device_card(device: &Device) -> Html {
    html! {
        <div class="di" key={device.mac.clone()}>
            <div class="ip">{&device.ip}</div>
            <div class="mt">
                <span class="vn">{&device.vendor}</span>
                {" · "}
                {&device.mac}
                if device.hostname != "Unknown" {
                    <br/>
                    {&device.hostname}
                }
            </div>
        </div>
    }
}

fn event_row(event: &DeviceEvent) -> Html {
    let name = if event.hostname != "Unknown" { &event.hostname } else { &event.vendor };
    html! {
        <div class="ei">
            <span class={classes!("eb", event.event_type.clone())}>{&event.event_type}</span>
            <span class="et">{format_time(event.timestamp)}</span>
            <span class="eh">{name}</span>
            <span class="eip">{&event.ip}</span>
        </div>
    }
}

#[function_component(App)]
fn app() -> Html {
    let state = use_reducer(Dashboard::default);
    let canvas = use_node_ref();

    {
        let canvas = canvas.clone();
        let dispatcher = state.dispatcher();
        use_effect_with((), move |_| {
            let graph = Rc::new(RefCell::new(GraphState::new()));
            if let Some(canvas) = canvas.cast::<HtmlCanvasElement>() {
                animate(canvas, graph.clone());
            }
            wasm_bindgen_futures::spawn_local(receive_updates(graph, dispatcher));
        });
    }

    let status_text = if state.connected { "connected" } else { "connecting..." };

    html! {
        <>
            <header>
                <h1>{"znet"}</h1>
                <span class="status">
                    <span class={classes!("dot", state.connected.then_some("on"))}></span>
                    <span>{status_text}</span>
                </span>
            </header>
            if let Some(error) = &state.error {
                <div class="err" role="alert">{"Scan failed: "}{error}</div>
            }
            <div class="main">
                <div class="gp">
                    <canvas ref={canvas}></canvas>
                </div>
                <div class="sb">
                    <div class="sb-h">{"Devices"}</div>
                    <div class="dl">
                        if state.devices.is_empty() {
                            <div class="em">{"waiting for scan data..."}</div>
                        } else {
                            { for state.devices.iter().map(device_card) }
                        }
                    </div>
                </div>
            </div>
            <div class="tl">
                <div class="tl-h">{"Timeline"}</div>
                <div class="evlog">
                    if state.events.is_empty() {
                        <div class="em">{"no events yet"}</div>
                    } else {
                        { for state.events.iter().map(event_row) }
                    }
                </div>
            </div>
        </>
    }
}

#[wasm_bindgen(start)]
pub fn start() {
    yew::Renderer::<App>::new().render();
}
