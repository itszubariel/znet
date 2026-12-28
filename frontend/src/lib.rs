use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{ CanvasRenderingContext2d, HtmlCanvasElement, MessageEvent, WebSocket };
use yew::prelude::*;
use chrono::{ DateTime, Local, Utc };

use znet_types::DeviceEvent;

const NODE_COLOR: &str = "#3fb950";
const SELF_COLOR: &str = "#58a6ff";
const EDGE_COLOR: &str = "#30363d";
const TEXT_COLOR: &str = "#c5cdd9";
const MARGIN: f64 = 40.0;

struct GraphNode {
    mac: String,
    ip: String,
    hostname: String,
    vendor: String,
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

    fn add_or_update(&mut self, mac: &str, ip: &str, hostname: &str, vendor: &str) {
        if let Some(n) = self.nodes.iter_mut().find(|n| n.mac == mac) {
            n.ip = ip.to_string();
            n.hostname = hostname.to_string();
            n.vendor = vendor.to_string();
            n.ta = 1.0;
            n.removed = false;
            return;
        }
        let angle = js_sys::Math::random() * std::f64::consts::PI * 2.0;
        let speed = 1.0 + js_sys::Math::random() * 2.0;
        self.nodes.push(GraphNode {
            mac: mac.to_string(),
            ip: ip.to_string(),
            hostname: hostname.to_string(),
            vendor: vendor.to_string(),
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

    fn remove(&mut self, mac: &str) {
        if let Some(n) = self.nodes.iter_mut().find(|n| n.mac == mac) {
            n.ta = 0.0;
            n.removed = true;
        }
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
            let label = if n.hostname != "Unknown" { &n.hostname } else { &n.ip };
            ctx.fill_text(label, n.x, n.y + n.r + 14.0).unwrap();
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

    fn device_list(&self) -> Vec<(&str, &str, &str, &str)> {
        let mut v: Vec<_> = self.nodes
            .iter()
            .filter(|n| !n.removed)
            .map(|n| (n.mac.as_str(), n.ip.as_str(), n.hostname.as_str(), n.vendor.as_str()))
            .collect();
        v.sort_by(|a, b| a.1.cmp(b.1));
        v
    }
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

#[function_component(App)]
fn app() -> Html {
    let graph = use_state(|| Rc::new(RefCell::new(GraphState::new())));
    let connected = use_state(|| false);
    let events = use_state(Vec::<DeviceEvent>::new);
    let graph_rev = use_state(|| 0u32);

    {
        let graph = graph.clone();
        let connected = connected.clone();
        let events = events.clone();
        let graph_rev = graph_rev.clone();
        use_effect_with((), move |_| {
            let window = web_sys::window().unwrap();
            let document = window.document().unwrap();

            let canvas: HtmlCanvasElement = document
                .get_element_by_id("cv")
                .unwrap()
                .unchecked_into();
            let gp: web_sys::HtmlElement = document
                .get_element_by_id("gp")
                .unwrap()
                .unchecked_into();

            let resize = {
                let canvas = canvas.clone();
                let gp = gp.clone();
                let graph = graph.clone();
                let window2 = window.clone();
                move || {
                    let rect = gp.get_bounding_client_rect();
                    let w = rect.width();
                    let h = rect.height();
                    let dpr = window2.device_pixel_ratio();
                    canvas.set_width((w * dpr) as u32);
                    canvas.set_height((h * dpr) as u32);
                    canvas.style().set_property("width", &format!("{}px", w)).unwrap();
                    canvas.style().set_property("height", &format!("{}px", h)).unwrap();
                    let mut g = graph.borrow_mut();
                    g.w = w;
                    g.h = h;
                    let ctx: CanvasRenderingContext2d = canvas
                        .get_context("2d")
                        .unwrap()
                        .unwrap()
                        .unchecked_into();
                    ctx.set_transform(dpr, 0.0, 0.0, dpr, 0.0, 0.0).unwrap();
                }
            };
            resize();

            let graph2 = graph.clone();
            let anim_fn: Rc<RefCell<Option<Closure<dyn FnMut()>>>> = Rc::new(RefCell::new(None));
            let anim_fn2 = anim_fn.clone();
            let canvas2 = canvas.clone();
            *anim_fn.borrow_mut() = Some(
                Closure::wrap(
                    Box::new(move || {
                        {
                            let mut g = graph2.borrow_mut();
                            g.tick();
                            let ctx: CanvasRenderingContext2d = canvas2
                                .get_context("2d")
                                .unwrap()
                                .unwrap()
                                .unchecked_into();
                            g.draw(&ctx);
                        }
                        let window = web_sys::window().unwrap();
                        let cb = anim_fn2.borrow();
                        let cb_ref = cb.as_ref().unwrap();
                        window.request_animation_frame(cb_ref.as_ref().unchecked_ref()).unwrap();
                    }) as Box<dyn FnMut()>
                )
            );
            {
                let cb = anim_fn.borrow();
                let cb_ref = cb.as_ref().unwrap();
                window.request_animation_frame(cb_ref.as_ref().unchecked_ref()).unwrap();
            }

            let ws_url = format!("ws://{}/ws", window.location().host().unwrap());
            let ws = WebSocket::new(&ws_url).unwrap();

            let graph4 = graph.clone();
            let events2 = events.clone();
            let graph_rev2 = graph_rev.clone();
            let onmessage_callback = Closure::<dyn FnMut(_)>::wrap(
                Box::new(move |e: MessageEvent| {
                    let data = e.data().as_string().unwrap();
                    let v: serde_json::Value = serde_json::from_str(&data).unwrap();
                    let msg_type = v["type"].as_str().unwrap_or("");
                    match msg_type {
                        "snapshot" => {
                            if let Some(devices) = v["devices"].as_array() {
                                let mut g = graph4.borrow_mut();
                                for d in devices {
                                    let mac = d["mac"].as_str().unwrap_or("");
                                    let ip = d["ip"].as_str().unwrap_or("");
                                    let hostname = d["hostname"].as_str().unwrap_or("");
                                    let vendor = d["vendor"].as_str().unwrap_or("");
                                    g.add_or_update(mac, ip, hostname, vendor);
                                }
                            }
                            graph_rev2.set(*graph_rev2 + 1);
                        }
                        "join" => {
                            let device = &v["device"];
                            let mac = device["mac"].as_str().unwrap_or("");
                            let ip = device["ip"].as_str().unwrap_or("");
                            let hostname = device["hostname"].as_str().unwrap_or("");
                            let vendor = device["vendor"].as_str().unwrap_or("");
                            graph4.borrow_mut().add_or_update(mac, ip, hostname, vendor);
                            graph_rev2.set(*graph_rev2 + 1);
                            let ev: DeviceEvent = serde_json
                                ::from_value(device.clone())
                                .unwrap_or(DeviceEvent {
                                    mac: mac.to_string(),
                                    ip: ip.to_string(),
                                    hostname: hostname.to_string(),
                                    vendor: vendor.to_string(),
                                    event_type: "join".to_string(),
                                    timestamp: chrono::Utc::now(),
                                });
                            let mut evs = (*events2).clone();
                            evs.insert(0, ev);
                            if evs.len() > 200 {
                                evs.truncate(200);
                            }
                            events2.set(evs);
                        }
                        "leave" => {
                            let device = &v["device"];
                            let mac = device["mac"].as_str().unwrap_or("");
                            let ip = device["ip"].as_str().unwrap_or("");
                            let hostname = device["hostname"].as_str().unwrap_or("");
                            let vendor = device["vendor"].as_str().unwrap_or("");
                            graph4.borrow_mut().remove(mac);
                            graph_rev2.set(*graph_rev2 + 1);
                            let ev = DeviceEvent {
                                mac: mac.to_string(),
                                ip: ip.to_string(),
                                hostname: hostname.to_string(),
                                vendor: vendor.to_string(),
                                event_type: "leave".to_string(),
                                timestamp: chrono::Utc::now(),
                            };
                            let mut evs = (*events2).clone();
                            evs.insert(0, ev);
                            if evs.len() > 200 {
                                evs.truncate(200);
                            }
                            events2.set(evs);
                        }
                        _ => {}
                    }
                }) as Box<dyn FnMut(_)>
            );
            ws.set_onmessage(Some(onmessage_callback.as_ref().unchecked_ref()));
            onmessage_callback.forget();

            let connected3 = connected.clone();
            let onopen_callback = Closure::<dyn FnMut()>::wrap(
                Box::new(move || {
                    connected3.set(true);
                }) as Box<dyn FnMut()>
            );
            ws.set_onopen(Some(onopen_callback.as_ref().unchecked_ref()));
            onopen_callback.forget();

            let connected4 = connected.clone();
            let onclose_callback = Closure::<dyn FnMut()>::wrap(
                Box::new(move || {
                    connected4.set(false);
                }) as Box<dyn FnMut()>
            );
            ws.set_onclose(Some(onclose_callback.as_ref().unchecked_ref()));
            onclose_callback.forget();

            || ()
        });
    }

    let _ = *graph_rev;
    let graph_ref = graph.borrow();
    let device_list = graph_ref.device_list();
    let event_list: Vec<_> = (*events).clone();

    let status_class = if *connected { "dot on" } else { "dot" };
    let status_text = if *connected { "connected" } else { "connecting..." };

    html! {
        <>
            <header>
                <h1>{"znet"}</h1>
                <span class="status">
                    <span class={status_class}></span>
                    <span>{status_text}</span>
                </span>
            </header>
            <div class="main">
                <div class="gp" id="gp">
                    <canvas id="cv"></canvas>
                </div>
                <div class="sb">
                    <div class="sb-h">{"Devices"}</div>
                    <div class="dl">
                        if device_list.is_empty() {
                            <div class="em">{"waiting for scan data..."}</div>
                        } else {
                            { for device_list.into_iter().map(|(mac, ip, hostname, vendor)| {
                                let hostname_str = if hostname != "Unknown" { hostname.to_string() } else { ip.to_string() };
                                html! {
                                    <div class="di">
                                        <div class="ip">{ip}</div>
                                        <div class="mt">
                                            <span class="vn">{vendor}</span>
                                            {" · "}
                                            {mac}
                                            <br/>
                                            {hostname_str}
                                        </div>
                                    </div>
                                }
                            })}
                        }
                    </div>
                </div>
            </div>
            <div class="tl">
                <div class="tl-h">{"Timeline"}</div>
                <div class="evlog">
                if event_list.is_empty() {
                    <div class="em">{"no events yet"}</div>
                } else {
                    { for event_list.into_iter().map(|ev| {
                        let ts = format_time(ev.timestamp);
                        let cls = format!("eb {}", ev.event_type);
                        html! {
                            <div class="ei">
                                <span class={cls}>{&ev.event_type}</span>
                                <span class="et">{ts}</span>
                                <span class="eh">{if ev.hostname != "Unknown" { ev.hostname.clone() } else { "Unknown".to_string() }}</span>
                                <span class="eip">{&ev.ip}</span>
                            </div>
                        }
                    })}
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
