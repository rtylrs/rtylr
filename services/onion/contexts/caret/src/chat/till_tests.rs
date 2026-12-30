use std::sync::Mutex;

use axum::extract::Json;
use axum::http::Method;
use axum::response::IntoResponse;
use chrono::NaiveDateTime;
use tower::ServiceExt;

use super::*;
use crate::chat_tools::wire_name;
use crate::domain::{
    BuddyAction, BuddyRoutine, BuddyRun, BuddySettings, ChatSession, ReplyFeedback,
};

const USER: i64 = 7;
const BUSINESS: i64 = 3;

/// Keeps chats in memory, and always has a saved note and a project.
#[derive(Default)]
struct Chats {
    sessions: Mutex<Vec<ChatSession>>,
    messages: Mutex<Vec<ConversationMessage>>,
}

impl Chats {
    fn add(&self, session_id: &str, metadata: Value, messages: &[(&str, Value)]) {
        self.sessions.lock().unwrap().push(ChatSession {
            session_id: session_id.into(),
            user_id: USER,
            metadata: metadata.to_string(),
            ..Default::default()
        });
        for (content, metadata) in messages {
            self.messages.lock().unwrap().push(ConversationMessage {
                session_id: session_id.into(),
                role: "user".into(),
                content: content.to_string(),
                metadata: metadata.to_string(),
                ..Default::default()
            });
        }
    }
}

#[async_trait]
impl CaretRepository for Chats {
    async fn buddy_settings(&self, _: i64) -> Result<Option<BuddySettings>, String> {
        unimplemented!()
    }
    async fn save_buddy_settings(&self, _: &BuddySettings) -> Result<(), String> {
        unimplemented!()
    }
    async fn buddy_runs(&self, _: i64) -> Result<Vec<BuddyRun>, String> {
        unimplemented!()
    }
    async fn buddy_actions(&self, _: i64, _: &str) -> Result<Vec<BuddyAction>, String> {
        unimplemented!()
    }
    async fn buddy_action(&self, _: i64, _: i64) -> Result<Option<BuddyAction>, String> {
        unimplemented!()
    }
    async fn claim_buddy_action(&self, _: i64, _: i64, _: i64, _: &str) -> Result<bool, String> {
        unimplemented!()
    }
    async fn finish_buddy_action(
        &self,
        _: i64,
        _: i64,
        _: i64,
        _: &str,
        _: &Value,
    ) -> Result<(), String> {
        unimplemented!()
    }
    async fn buddy_routines(&self, _: i64, _: i64) -> Result<Vec<BuddyRoutine>, String> {
        unimplemented!()
    }
    async fn create_buddy_routine(&self, _: &BuddyRoutine) -> Result<BuddyRoutine, String> {
        unimplemented!()
    }
    async fn buddy_routine(&self, _: i64, _: i64, _: i64) -> Result<Option<BuddyRoutine>, String> {
        unimplemented!()
    }
    async fn update_buddy_routine(&self, _: &BuddyRoutine) -> Result<(), String> {
        unimplemented!()
    }
    async fn delete_buddy_routine(&self, _: i64, _: i64, _: i64) -> Result<(), String> {
        unimplemented!()
    }
    async fn get_chat_session(
        &self,
        session_id: &str,
        user_id: i64,
        _: i64,
    ) -> Result<Option<ChatSession>, String> {
        Ok(self
            .sessions
            .lock()
            .unwrap()
            .iter()
            .find(|session| session.session_id == session_id && session.user_id == user_id)
            .cloned())
    }
    async fn create_chat_session(
        &self,
        session_id: &str,
        user_id: i64,
        _: &str,
        metadata: &str,
        _: i64,
    ) -> Result<Option<ChatSession>, String> {
        let session = ChatSession {
            session_id: session_id.into(),
            user_id,
            metadata: metadata.into(),
            ..Default::default()
        };
        self.sessions.lock().unwrap().push(session.clone());
        Ok(Some(session))
    }
    async fn latest_assistant_at(&self, _: &str) -> Result<Option<NaiveDateTime>, String> {
        unimplemented!()
    }
    async fn session_messages(&self, _: &str) -> Result<Vec<ConversationMessage>, String> {
        unimplemented!()
    }
    async fn context_messages(&self, session_id: &str) -> Result<Vec<ConversationMessage>, String> {
        Ok(self
            .messages
            .lock()
            .unwrap()
            .iter()
            .filter(|message| message.session_id == session_id)
            .cloned()
            .collect())
    }
    async fn create_message(
        &self,
        _: &str,
        _: i64,
        _: &str,
        _: &str,
        _: i32,
    ) -> Result<i64, String> {
        unimplemented!()
    }
    async fn save_chat_message(
        &self,
        session_id: &str,
        user_id: i64,
        role: &str,
        content: &str,
        _: i32,
        metadata: &Value,
    ) -> Result<i64, String> {
        let mut messages = self.messages.lock().unwrap();
        messages.push(ConversationMessage {
            session_id: session_id.into(),
            user_id,
            role: role.into(),
            content: content.into(),
            metadata: metadata.to_string(),
            ..Default::default()
        });
        Ok(messages.len() as i64)
    }
    async fn project_context(&self, _: &str, _: i64, _: i64) -> Result<Option<String>, String> {
        Ok(Some("PROJECT NOTE".into()))
    }
    async fn saved_memories(&self, _: i64, _: i64) -> Result<Vec<String>, String> {
        Ok(vec!["SAVED NOTE".into()])
    }
    async fn save_reply_feedback(&self, _: i64, _: &ReplyFeedback) -> Result<(), String> {
        unimplemented!()
    }
    async fn pending_reply_feedback_count(&self, _: i64) -> Result<i64, String> {
        unimplemented!()
    }
    async fn enqueue_due(&self, _: i64) -> Result<usize, String> {
        unimplemented!()
    }
}

struct Unlimited;

#[async_trait]
impl AiQuota for Unlimited {
    async fn reserve(&self, _: i64, _: i64) -> Result<Reservation, String> {
        Ok(Reservation::Allowed { reserved: 0 })
    }
    async fn reconcile(&self, _: i64, _: i64, _: i64, _: i64) {}
}

/// The chat route with a model and an API that write down what they are asked.
struct Bench {
    chats: Arc<Chats>,
    asked: Arc<Mutex<Vec<Value>>>,
    looked_up: Arc<Mutex<Vec<String>>>,
    router: Router,
}

struct Answer {
    session_id: String,
    events: String,
}

impl Bench {
    /// `turns` are the model's answers in order; after them it says "Done."
    async fn new(turns: Vec<Value>) -> Self {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let turns = Arc::new(Mutex::new(turns.into_iter()));
        let model = {
            let asked = asked.clone();
            Router::new().route(
                "/chat/completions",
                post(move |Json(body): Json<Value>| async move {
                    asked.lock().unwrap().push(body);
                    let delta = turns.lock().unwrap().next();
                    let delta = delta.unwrap_or_else(|| json!({"content": "Done."}));
                    let chunk = json!({"choices": [{"delta": delta, "finish_reason": "stop"}]});
                    format!("data: {chunk}\n\ndata: [DONE]\n\n")
                }),
            )
        };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base_url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, model).await });

        let looked_up = Arc::new(Mutex::new(Vec::new()));
        let gateway = Arc::new(ApiGateway::default());
        gateway.connect(Router::new().fallback({
            let looked_up = looked_up.clone();
            move |request: Request| async move {
                looked_up.lock().unwrap().push(request.uri().to_string());
                axum::Json(json!({"rows": []})).into_response()
            }
        }));
        let chats = Arc::new(Chats::default());
        let router = router(Arc::new(ChatService {
            repository: chats.clone(),
            quota: Arc::new(Unlimited),
            gateway,
            providers: vec![Provider {
                name: "test",
                model: "test",
                base_url,
                key: "test".into(),
            }],
            http: reqwest::Client::new(),
        }))
        .layer(Extension(AuthUser {
            user_id: USER,
            business_id: BUSINESS,
            ..Default::default()
        }));
        Self {
            chats,
            asked,
            looked_up,
            router,
        }
    }

    async fn ask(&self, headers: &[(&str, &str)], body: Value) -> Answer {
        let mut request = Request::builder()
            .method(Method::POST)
            .uri("/ai/generate-text-stream");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = self
            .router
            .clone()
            .oneshot(request.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let events = String::from_utf8(bytes.to_vec()).unwrap();
        let session_id = events
            .lines()
            .filter_map(|line| line.strip_prefix("data: "))
            .filter_map(|event| serde_json::from_str::<Value>(event).ok())
            .find(|event| event["type"] == "session")
            .and_then(|event| event["session_id"].as_str().map(str::to_string))
            .unwrap();
        Answer { session_id, events }
    }

    fn last_asked(&self) -> Value {
        self.asked.lock().unwrap().last().unwrap().clone()
    }
}

fn till_question(prompt: &str, session_id: &str) -> Value {
    json!({
        "prompt": prompt, "session_id": session_id, "project_id": "p1",
        "page_context": {"app": "pos"},
    })
}

fn names_a_tool() -> Value {
    json!({"tool_calls": [{
        "index": 0, "id": "a",
        "function": {"name": wire_name("erp.list_products"), "arguments": "{}"},
    }]})
}

#[tokio::test]
async fn each_sign_of_a_till_gives_how_to_help_without_tools() {
    let signs: [(&[(&str, &str)], Value); 3] = [
        (&[], json!({"app": "pos"})),
        (
            &[("origin", "https://pos.rtylr.com")],
            json!({"app": "dash"}),
        ),
        (&[("X-POS-Operator-Token", "t")], Value::Null),
    ];
    for (headers, page) in signs {
        let bench = Bench::new(vec![json!({"content": "Open Orders."})]).await;
        let answer = bench
            .ask(
                headers,
                json!({"prompt": "How do I refund an order?", "page_context": page}),
            )
            .await;
        let asked = bench.last_asked();
        assert!(asked.get("tools").is_none(), "{headers:?} {page}");
        assert!(asked["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("You cannot look up business records here."));
        assert!(bench.looked_up.lock().unwrap().is_empty());
        assert!(answer.events.contains("Open Orders."));
        assert!(!answer.events.contains(FAILED));
    }
}

#[tokio::test]
async fn the_portal_answers_with_tools_and_notes() {
    for app in ["dash", "flow", "insights"] {
        let bench = Bench::new(vec![names_a_tool()]).await;
        bench
            .ask(
                &[("origin", "https://portal.rtylr.com")],
                json!({
                    "prompt": "What is low on stock?", "project_id": "p1",
                    "page_context": {"app": app},
                }),
            )
            .await;
        let asked = bench.last_asked();
        assert_eq!(asked["tools"].as_array().unwrap().len(), READ_TOOLS.len());
        let prompt = asked["messages"][0]["content"].as_str().unwrap();
        assert!(prompt.contains("Look up business facts with the tools."));
        assert!(prompt.contains("SAVED NOTE") && prompt.contains("PROJECT NOTE"));
        // The currencies and the lookup that the model asked for.
        assert_eq!(bench.looked_up.lock().unwrap().len(), 2);
    }
}

#[tokio::test]
async fn a_tool_named_on_a_till_is_refused_and_the_answer_goes_on() {
    let bench = Bench::new(vec![names_a_tool()]).await;
    let answer = bench
        .ask(&[], till_question("What is low on stock?", ""))
        .await;
    assert!(bench.looked_up.lock().unwrap().is_empty());
    let asked = bench.last_asked();
    let messages = asked["messages"].as_array().unwrap();
    assert!(messages.last().unwrap()["content"]
        .as_str()
        .unwrap()
        .contains("Lookups are not available on the till."));
    assert!(answer.events.contains("Done."));
    assert!(!answer.events.contains("tool_call"));
}

#[tokio::test]
async fn a_till_chat_starts_fresh() {
    let bench = Bench::new(vec![]).await;
    bench.chats.add(
        "old",
        json!({"business_id": BUSINESS}),
        &[("EARLIER", json!({}))],
    );
    for session_id in ["old", "unknown"] {
        let answer = bench
            .ask(&[], till_question("How do I hold an order?", session_id))
            .await;
        assert_ne!(answer.session_id, session_id);
        let asked = bench.last_asked().to_string();
        for text in ["EARLIER", "SAVED NOTE", "PROJECT NOTE"] {
            assert!(!asked.contains(text), "{text}");
        }
    }
}

#[tokio::test]
async fn a_till_continues_its_own_chat() {
    let bench = Bench::new(vec![json!({"content": "Press Hold."})]).await;
    let first = bench
        .ask(&[], till_question("How do I hold an order?", ""))
        .await;
    // Written in the same chat from the Portal.
    bench
        .chats
        .messages
        .lock()
        .unwrap()
        .push(ConversationMessage {
            session_id: first.session_id.clone(),
            role: "assistant".into(),
            content: "FROM THE PORTAL".into(),
            metadata: "{}".into(),
            ..Default::default()
        });
    let second = bench
        .ask(&[], till_question("And then?", &first.session_id))
        .await;
    assert_eq!(second.session_id, first.session_id);
    let messages = bench.last_asked()["messages"].clone();
    let said: Vec<&str> = messages.as_array().unwrap()[1..]
        .iter()
        .map(|message| message["content"].as_str().unwrap())
        .collect();
    assert_eq!(
        said,
        ["How do I hold an order?", "Press Hold.", "And then?"]
    );
}
