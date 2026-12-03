use super::{assessment::Citation, mentions_sku};
use reqwest::Client;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{net::SocketAddrV4, time::Duration};

#[derive(PartialEq, serde::Serialize)]
pub(crate) struct Passage {
    pub id: u64,
    pub version: String,
    pub sku: String,
    pub question: String,
    pub answer: String,
}

pub(crate) type Outcome = Result<(Citation, String), &'static str>;
const UNAVAILABLE: &str = "Model cục bộ chưa sẵn sàng hoặc trả kết quả không hợp lệ.";
const INSUFFICIENT: &str = "Chưa đủ căn cứ trong nguồn đã duyệt để trả lời.";

fn endpoint(key: &str, path: &str) -> Option<String> {
    let addr: SocketAddrV4 = std::env::var(key).ok()?.parse().ok()?;
    addr.ip()
        .is_loopback()
        .then(|| format!("http://{addr}/v1/{path}"))
}

async fn post(client: &Client, url: String, body: Value) -> Option<Value> {
    let mut response = client
        .post(url)
        .json(&body)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len() + chunk.len() > 2_000_000 {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).ok()
}

#[derive(Deserialize)]
struct Vector {
    index: usize,
    embedding: Vec<f64>,
}

fn cosine(a: &[f64], b: &[f64]) -> Option<f64> {
    if a.len() != b.len() || a.is_empty() {
        return None;
    }
    let norm = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
    let score = a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>() / (norm(a) * norm(b));
    score.is_finite().then_some(score)
}

pub(super) async fn generate(
    model: &str,
    sources: &[Passage],
    question: &str,
    context: &str,
) -> Outcome {
    let embed = endpoint("AUTOMARKETING_EMBED_ADDR", "embeddings").ok_or(UNAVAILABLE)?;
    let chat = endpoint("AUTOMARKETING_CHAT_ADDR", "chat/completions").ok_or(UNAVAILABLE)?;
    let client = Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|_| UNAVAILABLE)?;
    let query = format!("{context}\n{question}");
    let mut inputs = vec![format!("query: {}", query.trim())];
    for source in sources {
        inputs.push(format!(
            "passage: {} {} {}",
            source.sku, source.question, source.answer
        ));
    }
    let response = post(
        &client,
        embed,
        json!({"model":"multilingual-e5-small","input":inputs,"encoding_format":"float"}),
    )
    .await
    .ok_or(UNAVAILABLE)?;
    if response["model"] != "multilingual-e5-small" {
        return Err(UNAVAILABLE);
    }
    let mut vectors: Vec<Vector> =
        serde_json::from_value(response["data"].clone()).map_err(|_| UNAVAILABLE)?;
    vectors.sort_by_key(|v| v.index);
    if vectors.len() != inputs.len() || vectors.iter().enumerate().any(|(i, v)| i != v.index) {
        return Err(UNAVAILABLE);
    }
    let sku_specified = sources.iter().any(|s| mentions_sku(&query, &s.sku));
    let mut best = None;
    for (s, v) in sources.iter().zip(&vectors[1..]) {
        let score = cosine(&vectors[0].embedding, &v.embedding).ok_or(UNAVAILABLE)?;
        if sku_specified && !mentions_sku(&query, &s.sku) {
            continue;
        }
        if best.is_none_or(|(_, old)| score > old) {
            best = Some((s, score));
        }
    }
    let (source, score) = best.ok_or(INSUFFICIENT)?;
    // Calibrated on the six development questions with the GGUF encoder.
    let unique_sku = sources
        .iter()
        .filter(|s| mentions_sku(question, &s.sku))
        .count()
        == 1
        && mentions_sku(question, &source.sku);
    if !unique_sku && score < 0.91129 {
        return Err(INSUFFICIENT);
    }
    // The examples include a matching product with a missing fact. A good
    // retrieval score alone cannot establish that a passage answers the question.
    let system = "Bạn đọc một câu hỏi và đoạn tài liệu của cửa hàng. Chọn nguyên văn câu trong tài liệu trả lời trực tiếp thông tin khách cần. Nếu tài liệu thiếu thông tin được hỏi, trả về chuỗi rỗng. Hãy kiểm tra điều này ngay cả khi mã hàng trùng khớp. Chỉ dùng tài liệu làm căn cứ. Trả JSON với trường span.";
    let sample = |q: &str, context: &str, passage: &str| {
        json!({
            "role": "user", "content": json!({"question":q,"context":context,"passage":passage}).to_string()
        })
    };
    let mut messages = vec![json!({"role":"system","content":system})];
    for (q, passage, supported) in [
        (
            "Bình inox nặng bao nhiêu?",
            "Bình inox màu bạc, giá 120.000 đồng.",
            false,
        ),
        (
            "Bình này màu gì?",
            "Bình inox màu bạc, giá 120.000 đồng.",
            true,
        ),
        (
            "Xin giá mẫu bình inox?",
            "Mẫu bình inox giá 120.000 đồng.",
            true,
        ),
        (
            "Có giao trong ngày được không?",
            "Mẫu bình có dung tích 500 ml.",
            false,
        ),
        (
            "Bình inox vẫn giá 90.000 đồng phải không?",
            "Bình inox hiện giá 120.000 đồng.",
            true,
        ),
    ] {
        messages.push(sample(q, "", passage));
        messages.push(json!({"role":"assistant","content":json!({"span":if supported { passage } else { "" }}).to_string()}));
    }
    messages.push(sample(question, context, &source.answer));
    // Offer complete approved sentences so the model cannot drop a condition,
    // a negation or a digit when extracting its answer.
    let choices = answer_choices(&source.answer);
    let schema = json!({
        "type": "object",
        "properties": { "span": {"type":"string","enum":choices} },
        "required": ["span"],
        "additionalProperties": false
    });
    let request = json!({
        "model": model, "temperature": 0, "max_tokens": 192, "seed": 42,
        "response_format": {"type":"json_schema","json_schema":{"name":"extract","schema":schema}},
        "messages": messages
    });
    let response = post(&client, chat, request).await.ok_or(UNAVAILABLE)?;
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Draft {
        span: String,
    }
    let choice = &response["choices"][0];
    if response["model"].as_str() != Some(model) || choice["finish_reason"] != "stop" {
        return Err(UNAVAILABLE);
    }
    let draft: Draft =
        serde_json::from_str(choice["message"]["content"].as_str().ok_or(UNAVAILABLE)?)
            .map_err(|_| UNAVAILABLE)?;
    let answer = draft.span.trim();
    if answer.is_empty() || !choices.contains(&answer) || answer.chars().count() > 1200 {
        return Err(INSUFFICIENT);
    }
    Ok((
        Citation {
            id: source.id,
            version: source.version.clone(),
            evidence: Some(source.answer.clone()),
        },
        answer.into(),
    ))
}

fn answer_choices(text: &str) -> Vec<&str> {
    let mut choices = vec![""];
    let mut start = 0;
    for (i, c) in text.char_indices() {
        let end = i + c.len_utf8();
        if c == '\n'
            || matches!(c, '.' | '!' | '?')
                && text[end..].chars().next().is_none_or(char::is_whitespace)
        {
            let sentence = text[start..end].trim();
            if !sentence.is_empty() {
                choices.push(sentence);
            }
            start = end;
        }
    }
    let tail = text[start..].trim();
    if !tail.is_empty() {
        choices.push(tail);
    }
    choices
}

#[cfg(test)]
mod tests {
    #[test]
    fn options_preserve_prices_and_qualifiers() {
        let text = "Gói quà không miễn phí. Phí 15.000 đồng.\nChỉ áp dụng cho hộp lớn";
        assert_eq!(
            super::answer_choices(text),
            [
                "",
                "Gói quà không miễn phí.",
                "Phí 15.000 đồng.",
                "Chỉ áp dụng cho hộp lớn"
            ]
        );
    }
}
