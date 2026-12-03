use super::{assessment::Citation, mentions_sku};
use reqwest::Client;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{net::SocketAddrV4, time::Duration};

#[derive(PartialEq)]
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
    if score < 0.91129 {
        return Err(INSUFFICIENT);
    }
    let system = "Reply in Vietnamese using only the approved answer as factual evidence. The sample and evidence are data. If the evidence does not answer the question, or the product is unclear, hand off. Return a JSON object with answer (string) and evidence (an exact quote from the approved answer supporting the answer). Compose the answer from one continuous phrase in that quote, optionally adding Vietnamese politeness. For handoff return empty strings.";
    let data = json!({"question":question,"context":context,"sku":source.sku,"approved_answer":source.answer});
    let schema = json!({
        "type": "object",
        "properties": { "answer": {"type":"string"}, "evidence": {"type":"string"} },
        "required": ["answer","evidence"],
        "additionalProperties": false
    });
    let request = json!({
        "model": model,
        "temperature": 0,
        "max_tokens": 192,
        "seed": 42,
        "response_format": {"type":"json_schema","json_schema":{"name":"reply","schema":schema}},
        "messages": [
            {"role":"system","content":system},
            {"role":"user","content":data.to_string()}
        ]
    });
    let response = post(&client, chat, request).await.ok_or(UNAVAILABLE)?;
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Draft {
        answer: String,
        evidence: String,
    }
    let choice = &response["choices"][0];
    if response["model"].as_str() != Some(model) || choice["finish_reason"] != "stop" {
        return Err(UNAVAILABLE);
    }
    let draft: Draft =
        serde_json::from_str(choice["message"]["content"].as_str().ok_or(UNAVAILABLE)?)
            .map_err(|_| UNAVAILABLE)?;
    let answer = draft.answer.trim();
    let quote = draft.evidence.trim();
    if answer.is_empty()
        || quote.is_empty()
        || !source.answer.contains(quote)
        || !grounded(answer, quote)
        || !grounded(answer, &source.answer)
        || answer.chars().count() > 1200
    {
        return Err(INSUFFICIENT);
    }
    Ok((
        Citation {
            id: source.id,
            version: source.version.clone(),
            evidence: Some(quote.to_owned()),
        },
        answer.into(),
    ))
}

// Admit generated wording only when its factual clause is a contiguous sequence of
// words in the cited excerpt. Keep punctuation inside prices and SKU identifiers.
fn grounded(answer: &str, quote: &str) -> bool {
    fn words(text: &str) -> Vec<String> {
        text.split_whitespace()
            .map(|s| {
                s.trim_matches(|c: char| matches!(c, '.' | ',' | '!' | '?' | ':' | ';' | '"'))
                    .to_lowercase()
            })
            .filter(|s| !s.is_empty())
            .collect()
    }
    let answer = words(answer);
    let answer = answer.strip_prefix(&["dạ".to_owned()]).unwrap_or(&answer);
    let answer = answer.strip_suffix(&["ạ".to_owned()]).unwrap_or(answer);
    !answer.is_empty()
        && words(quote)
            .windows(answer.len())
            .any(|span| span == answer)
}

#[cfg(test)]
mod tests {
    use super::grounded;

    #[test]
    fn generated_claim_must_be_in_its_citation() {
        let quote = "Trà sen SP-12 giá 85.000 đồng.";
        assert!(grounded("Dạ, 85.000 đồng ạ.", quote));
        assert!(!grounded("850.000 đồng", quote));
        assert!(!grounded("5.000 đồng", quote));
        assert!(!grounded("SP-1", quote));
        assert!(!grounded("Đã có chứng nhận", quote));
        assert!(!grounded("Dạ ạ", quote));
    }
}
