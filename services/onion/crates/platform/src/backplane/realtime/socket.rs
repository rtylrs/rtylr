use super::*;
use crate::{auth::JwtHelper, http::first_query_value, origins};
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        FromRequestParts, Request,
    },
    routing::get,
};
use futures_util::StreamExt;
use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
};
use tokio::{
    sync::broadcast::error::RecvError,
    time::{interval, Instant},
};

#[async_trait::async_trait]
pub trait Membership: Send + Sync {
    async fn allowed(&self, user: i64, scope: &str, id: i64) -> bool;
}
struct Hub {
    bus: Arc<Backplane>,
    jwt: JwtHelper,
    membership: Arc<dyn Membership>,
    counts: Mutex<HashMap<i64, usize>>,
    ping_every: Duration,
    pong_within: Duration,
}
struct Lease {
    hub: Arc<Hub>,
    user: i64,
}
impl Drop for Lease {
    fn drop(&mut self) {
        let mut counts = self.hub.counts.lock().unwrap();
        if let Some(n) = counts.get_mut(&self.user) {
            *n -= 1;
            if *n == 0 {
                counts.remove(&self.user);
            }
        }
    }
}
impl Hub {
    fn reserve(self: &Arc<Self>, user: i64) -> Option<Lease> {
        let mut counts = self.counts.lock().unwrap();
        let n = counts.entry(user).or_default();
        if *n >= 8 {
            return None;
        }
        *n += 1;
        Some(Lease {
            hub: self.clone(),
            user,
        })
    }
}
impl Lease {
    async fn allowed(&self, topic: &str) -> bool {
        let Some((scope, raw)) = topic.split_once(':') else {
            return false;
        };
        if !raw.bytes().all(|c| c.is_ascii_digit()) {
            return false;
        }
        let Ok(id) = raw.parse::<i64>() else {
            return false;
        };
        if id <= 0 {
            return false;
        }
        if scope == "user" {
            return self.user == id;
        }
        self.hub.membership.allowed(self.user, scope, id).await
    }
}
pub fn sockets(bus: Arc<Backplane>, jwt: JwtHelper, membership: Arc<dyn Membership>) -> Router {
    if let Some(node) = bus.nodes.first() {
        let client = node.client.clone();
        let events = bus.events.clone();
        tokio::spawn(async move {
            loop {
                if let Ok(mut sub) = client.get_async_pubsub().await {
                    if sub.subscribe("wsbus-events").await.is_ok() {
                        let mut messages = sub.on_message();
                        while let Some(msg) = messages.next().await {
                            if let Ok(event) =
                                serde_json::from_slice::<Event>(msg.get_payload_bytes())
                            {
                                let _ = events.send(event);
                            }
                        }
                    }
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        });
    }
    routes(Arc::new(Hub {
        bus,
        jwt,
        membership,
        counts: Default::default(),
        ping_every: Duration::from_secs(30),
        pong_within: Duration::from_secs(10),
    }))
}
fn routes(hub: Arc<Hub>) -> Router {
    Router::new()
        .route("/pos/ws", get(open))
        .route("/dash/ws", get(open))
        .route("/flow/ws", get(open))
        .with_state(hub)
}
async fn open(State(h): State<Arc<Hub>>, req: Request) -> Response {
    let (mut parts, _) = req.into_parts();
    let user = match first_query_value(parts.uri.query(), "ticket").filter(|v| !v.is_empty()) {
        Some(ticket) => h.bus.consume(&ticket).await,
        None => parts
            .headers
            .get("authorization")
            .and_then(|s| s.to_str().ok())
            .and_then(|s| s.strip_prefix("Bearer "))
            .and_then(|token| h.jwt.access_token_claims(token.trim()).ok())
            .map(|c| c.user_id),
    };
    let Some(user) = user.filter(|v| *v > 0) else {
        return (StatusCode::UNAUTHORIZED, "unauthorized\n").into_response();
    };
    if let Some(origin) = parts.headers.get("origin") {
        if !origin.to_str().is_ok_and(origins::is_allowed) {
            return (StatusCode::FORBIDDEN, "origin not allowed\n").into_response();
        }
    }
    let Some(lease) = h.reserve(user) else {
        return (StatusCode::TOO_MANY_REQUESTS, "too many connections\n").into_response();
    };
    match WebSocketUpgrade::from_request_parts(&mut parts, &()).await {
        Ok(ws) => ws
            .max_message_size(32768)
            .on_upgrade(move |socket| session(socket, lease)),
        Err(e) => e.into_response(),
    }
}
#[derive(Deserialize, Default)]
#[serde(default)]
struct Control {
    op: String,
    topics: Vec<String>,
}
fn response(op: &str, topics: Vec<String>, error: &str) -> serde_json::Value {
    let mut msg = serde_json::json!({"op":op});
    if !topics.is_empty() {
        msg["topics"] = topics.into()
    }
    if !error.is_empty() {
        msg["error"] = error.into()
    }
    msg
}
async fn send(ws: &mut WebSocket, msg: Message) -> bool {
    matches!(
        timeout(Duration::from_secs(5), ws.send(msg)).await,
        Ok(Ok(()))
    )
}
async fn session(mut ws: WebSocket, lease: Lease) {
    let mut events = lease.hub.bus.events.subscribe();
    let mut topics = HashSet::new();
    let mut tick = interval(lease.hub.ping_every);
    tick.tick().await;
    let mut window = Instant::now();
    let mut count = 0;
    // A peer that vanished without closing still accepts pings into its TCP
    // buffer, so only its silence shows it is gone. Ending the session frees
    // its slot; otherwise dead tabs fill the user's limit and every new tab
    // is refused.
    let mut silent_since: Option<Instant> = None;
    loop {
        let mut replies = Vec::new();
        let deadline = silent_since.map(|since| since + lease.hub.pong_within);
        tokio::select! {
            _=async{match deadline{Some(at)=>tokio::time::sleep_until(at).await,None=>std::future::pending().await}}=>return,
            _=tick.tick()=>{
                if !send(&mut ws,Message::Ping(Default::default())).await{return}
                silent_since.get_or_insert_with(Instant::now);
            }
            event=events.recv()=>{
                let event=match event{Ok(e)=>e,Err(RecvError::Lagged(_))=>continue,Err(_)=>return};
                if !topics.contains(&event.topic){continue}
                if !lease.allowed(&event.topic).await{topics.remove(&event.topic);continue}
                replies.push(serde_json::json!({"op":"event","event":event}));
            }
            frame=ws.recv()=>{
                let Some(Ok(frame))=frame else{return};
                silent_since=None;
                let data=match frame{Message::Text(v)=>v.as_bytes().to_vec(),Message::Binary(v)=>v.to_vec(),Message::Close(_)=>return,_=>continue};
                match serde_json::from_slice::<Control>(&data){
                    Err(_)=>replies.push(response("error",vec![],"invalid json")),
                    Ok(c)=>match c.op.as_str(){
                        "ping"=>replies.push(response("pong",vec![],"")),
                        "unsubscribe"=>{for t in &c.topics{topics.remove(t);}replies.push(response("unsubscribed",c.topics,""))},
                        "subscribe"=>{
                            if window.elapsed()>=Duration::from_secs(1){window=Instant::now();count=0}
                            count+=1;
                            if count>100{replies.push(response("error",vec![],"rate limited"))}else{
                                let mut accepted=Vec::new();
                                let mut refused=Vec::new();
                                for t in c.topics.into_iter().take(64){
                                    if !lease.allowed(&t).await{continue}
                                    if topics.len()>=256&&!topics.contains(&t){refused.push(t);continue}
                                    topics.insert(t.clone());
                                    accepted.push(t);
                                }
                                replies.push(response("subscribed",accepted,""));
                                if !refused.is_empty(){replies.push(response("error",refused,"topic limit reached"))}
                            }
                        }
                        op=>replies.push(response("error",vec![],&format!("unknown op: {op}")))
                    }
                }
            }
        }
        for reply in replies {
            if !send(&mut ws, Message::Text(reply.to_string().into())).await {
                return;
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    struct Deny;
    #[async_trait::async_trait]
    impl Membership for Deny {
        async fn allowed(&self, _: i64, _: &str, _: i64) -> bool {
            false
        }
    }
    fn hub(ping_every: Duration, pong_within: Duration) -> Arc<Hub> {
        Arc::new(Hub {
            bus: Arc::new(Backplane::new(vec![])),
            jwt: JwtHelper::new("test", "onion-platform", Duration::from_secs(30)),
            membership: Arc::new(Deny),
            counts: Default::default(),
            ping_every,
            pong_within,
        })
    }
    #[tokio::test]
    async fn user_topics_and_connection_limits_are_per_identity() {
        let hub = hub(Duration::from_secs(30), Duration::from_secs(10));
        let mut leases = (0..8).map(|_| hub.reserve(9).unwrap()).collect::<Vec<_>>();
        assert!(hub.reserve(9).is_none());
        assert!(hub.reserve(10).is_some());
        assert!(leases[0].allowed("user:9").await);
        for topic in ["user:10", "user:9:1", "business:9", "user:+9", "user:"] {
            assert!(!leases[0].allowed(topic).await)
        }
        leases.pop();
        assert!(hub.reserve(9).is_some());
        let mut subscriber = hub.bus.events.subscribe();
        hub.bus.notification_updated(9).await;
        let event = subscriber.recv().await.unwrap();
        assert_eq!(
            (event.topic.as_str(), event.kind.as_str()),
            ("user:9", "notification.updated")
        );
    }

    async fn serve(hub: Arc<Hub>) -> std::net::SocketAddr {
        use crate::http::{
            compression_middleware, cors_middleware, recover_middleware,
            request_timeout_middleware, security_headers_middleware,
        };
        use axum::middleware::from_fn;
        let user = crate::auth::AuthUser {
            user_id: 9,
            ..Default::default()
        };
        let router = super::super::tickets(hub.bus.clone())
            .layer(Extension(user))
            .merge(routes(hub))
            .layer(from_fn(request_timeout_middleware))
            .layer(from_fn(compression_middleware))
            .layer(from_fn(cors_middleware))
            .layer(from_fn(security_headers_middleware))
            .layer(from_fn(recover_middleware));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(
                listener,
                router.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .await
            .unwrap()
        });
        addr
    }
    async fn connect(
        addr: std::net::SocketAddr,
        path: &str,
    ) -> tokio_tungstenite::WebSocketStream<tokio::net::TcpStream> {
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        let ticket: serde_json::Value = reqwest::Client::new()
            .post(format!("http://{addr}{path}-ticket"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let ticket = ticket["ticket"].as_str().unwrap();
        let mut request = format!("ws://{addr}{path}?ticket={ticket}")
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert("origin", "https://app.voxire.com".parse().unwrap());
        let tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
        tokio_tungstenite::client_async(request, tcp)
            .await
            .unwrap()
            .0
    }
    async fn next_text(
        ws: &mut tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>,
    ) -> serde_json::Value {
        use tokio_tungstenite::tungstenite::Message as Frame;
        loop {
            match timeout(Duration::from_secs(5), ws.next()).await.unwrap() {
                Some(Ok(Frame::Text(text))) => return serde_json::from_str(&text).unwrap(),
                Some(Ok(_)) => continue,
                other => panic!("socket ended: {other:?}"),
            }
        }
    }
    #[tokio::test]
    async fn dash_socket_delivers_the_bell_through_the_middleware_stack() {
        use futures_util::SinkExt;
        use tokio_tungstenite::tungstenite::Message as Frame;
        let hub = hub(Duration::from_secs(30), Duration::from_secs(10));
        let addr = serve(hub.clone()).await;
        let mut ws = connect(addr, "/dash/ws").await;
        ws.send(Frame::text(r#"{"op":"subscribe","topics":["user:9"]}"#))
            .await
            .unwrap();
        assert_eq!(next_text(&mut ws).await["topics"][0], "user:9");
        hub.bus.notification_updated(9).await;
        let event = next_text(&mut ws).await;
        assert_eq!(event["op"], "event");
        assert_eq!(event["event"]["type"], "notification.updated");
    }
    #[tokio::test]
    async fn a_peer_that_stops_answering_pings_gives_its_slot_back() {
        let hub = hub(Duration::from_millis(100), Duration::from_millis(200));
        let addr = serve(hub.clone()).await;
        // Never read: the client sends no pong, like a browser that vanished
        // without closing its connection.
        let silent =
            futures_util::future::join_all((0..8).map(|_| connect(addr, "/dash/ws"))).await;
        assert_eq!(hub.counts.lock().unwrap().get(&9), Some(&8));
        let released = timeout(Duration::from_secs(5), async {
            while hub.counts.lock().unwrap().contains_key(&9) {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await;
        assert!(
            released.is_ok(),
            "silent sockets still hold the user's slots"
        );
        // A client that reads its socket answers each ping and stays connected.
        use tokio_tungstenite::tungstenite::Message as Frame;
        let mut ws = connect(addr, "/dash/ws").await;
        let mut pings = 0;
        while pings < 4 {
            match timeout(Duration::from_secs(5), ws.next()).await.unwrap() {
                Some(Ok(Frame::Ping(_))) => pings += 1,
                Some(Ok(_)) => {}
                other => panic!("an answering socket was closed: {other:?}"),
            }
        }
        assert_eq!(hub.counts.lock().unwrap().get(&9), Some(&1));
        drop(silent);
    }
}
