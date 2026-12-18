use async_trait::async_trait;
use onion_platform::email::ContactError;
use onion_websitelead::application::{sync_audience, Audience, SubscriberStore};
use std::sync::Mutex;

#[derive(Default)]
struct Subscribers(Mutex<Vec<(i64, bool)>>);

#[async_trait]
impl SubscriberStore for Subscribers {
    async fn pending(&self, _: i32, _: i32) -> Result<Vec<(i64, String)>, String> {
        Ok(["bad", "good", "restricted", "unreached"]
            .into_iter()
            .enumerate()
            .map(|(i, local)| (i as i64, format!("{local}@example.invalid")))
            .collect())
    }
    async fn synced(&self, id: i64, _: &str) -> Result<(), String> {
        self.0.lock().unwrap().push((id, true));
        Ok(())
    }
    async fn failed(&self, id: i64, _: &str) -> Result<(), String> {
        self.0.lock().unwrap().push((id, false));
        Ok(())
    }
}

struct Contacts;
#[async_trait]
impl Audience for Contacts {
    async fn subscribe(&self, _: &str, email: &str) -> Result<String, ContactError> {
        match email {
            "bad@example.invalid" => Err(ContactError::Rejected("invalid address".into())),
            "good@example.invalid" => Ok("contact".into()),
            "restricted@example.invalid" => Err(ContactError::Credentials),
            _ => panic!("contact attempted after authorization failure"),
        }
    }
}

#[tokio::test]
async fn rejection_continues_but_credentials_stop_without_consuming_retries() {
    let subscribers = Subscribers::default();
    assert!(sync_audience(&subscribers, &Contacts, "test")
        .await
        .is_err());
    assert_eq!(*subscribers.0.lock().unwrap(), [(0, false), (1, true)]);
}

#[tokio::test]
async fn unconfigured_audience_leaves_subscribers_untouched() {
    let subscribers = Subscribers::default();
    sync_audience(&subscribers, &Contacts, "").await.unwrap();
    assert!(subscribers.0.lock().unwrap().is_empty());
}
