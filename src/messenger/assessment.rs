use super::{inference::Passage, mentions_sku};
use serde::Serialize;
use serde_json::Value;
use sqlx::{MySql, Row, Transaction};

#[derive(Serialize, PartialEq)]
pub struct Assessment {
    pub page_id: u64,
    pub agent_id: u64,
    pub agent: String,
    pub revision: u32,
    pub skill: Option<&'static str>,
    pub decision: &'static str,
    pub reason: Option<&'static str>,
    pub answer: Option<String>,
    pub source: Option<Citation>,
}

#[derive(Serialize, PartialEq)]
pub struct Citation {
    pub id: u64,
    pub version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
}

/// A read-only decision. Delivery, conversation state and outbox are outside this path.
/// Live runs supply their pinned revision. Tests use the latest revision of the routed agent.
pub(crate) async fn prepare(
    tx: &mut Transaction<'_, MySql>,
    page: u64,
    run_id: Option<u64>,
    question: &str,
    context: &str,
) -> sqlx::Result<Option<Prepared>> {
    let route = sqlx::query(
        "SELECT a.id,a.name,r.revision,COALESCE(active.model,r.model) AS model,CAST(r.manifest AS CHAR CHARACTER SET utf8mb4) AS manifest FROM messenger_routes rt
        JOIN agents a ON a.id=rt.agent_id AND a.messenger_page_id=rt.page_id
        JOIN agent_revisions r ON r.agent_id=a.id
        LEFT JOIN runs active ON active.id=? AND active.agent_id=a.id AND active.revision_id=r.id
        WHERE rt.page_id=? AND (? IS NULL OR active.id IS NOT NULL) ORDER BY r.revision DESC LIMIT 1 FOR SHARE",
    )
    .bind(run_id)
    .bind(page)
    .bind(run_id)
    .fetch_optional(tx.as_mut())
    .await?;
    let Some(route) = route else { return Ok(None) };
    let agent_id: u64 = route.try_get("id")?;
    let manifest: Value = serde_json::from_str(route.try_get("manifest")?)
        .map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
    let mut result = Assessment {
        page_id: page,
        agent_id,
        agent: route.try_get("name")?,
        revision: route.try_get("revision")?,
        skill: None,
        decision: "handoff",
        reason: Some("Không có một nguồn đã duyệt khớp duy nhất."),
        answer: None,
        source: None,
    };
    let input = format!("{context}\n{question}");
    if let Some(skills) = manifest.get("skills") {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Skill {
            id: String,
            phrases: Vec<String>,
        }
        let configured = serde_json::from_value::<Vec<Skill>>(skills.clone());
        match configured.as_deref() {
            Ok([]) => {}
            Ok([skill])
                if skill.id == "handoff-phrases-v1"
                    && !skill.phrases.is_empty()
                    && skill.phrases.iter().all(|phrase| !phrase.trim().is_empty()) =>
            {
                result.skill = Some("handoff-phrases-v1");
                let lower = input.to_lowercase();
                if skill
                    .phrases
                    .iter()
                    .any(|phrase| lower.contains(&phrase.trim().to_lowercase()))
                {
                    result.reason = Some("Nội dung mẫu khớp quy tắc bàn giao của agent.");
                    return Ok(Some(Prepared::exact(result)));
                }
            }
            _ => {
                result.reason = Some("Skill của revision chưa sẵn sàng.");
                return Ok(Some(Prepared::exact(result)));
            }
        }
    }
    // A source is eligible only through its approved example in this Page's inbox.
    let rows = sqlx::query(
        "SELECT s.id,HEX(s.version_hash) AS hash,
        CAST(v.case_snapshot->>'$.sku' AS CHAR CHARACTER SET utf8mb4) AS sku,
        CAST(v.case_snapshot->>'$.question' AS CHAR CHARACTER SET utf8mb4) AS approved_question,
        v.approved_answer AS answer FROM messenger_reviews v
        JOIN knowledge_sources s ON s.id=v.source_id AND s.agent_id=v.agent_id AND s.status='ready'
        JOIN messenger_messages m ON m.id=v.message_id AND m.author='agent'
        JOIN messenger_conversations c ON c.id=m.conversation_id
        JOIN pages p ON p.id=c.page_id AND p.owner_id=v.approved_by
        WHERE c.page_id=? AND v.agent_id=? AND JSON_TYPE(v.case_snapshot->'$.sku')='STRING'
        AND JSON_TYPE(v.case_snapshot->'$.question')='STRING' AND LENGTH(TRIM(v.approved_answer))>0 ORDER BY s.id LIMIT ? FOR SHARE",
    )
    .bind(page)
    .bind(agent_id)
    .bind(if manifest.get("messenger_assessment").is_some() { 33u64 } else { u64::MAX })
    .fetch_all(tx.as_mut())
    .await?;
    if let Some(mode) = manifest.get("messenger_assessment") {
        if mode != "local-rag-v1" || rows.len() > 32 {
            result.reason = Some("Cấu hình suy luận hoặc số nguồn vượt phạm vi hỗ trợ.");
            return Ok(Some(Prepared::exact(result)));
        }
        let mut passages = Vec::new();
        for row in &rows {
            passages.push(Passage {
                id: row.try_get("id")?,
                version: row.try_get("hash")?,
                sku: row.try_get("sku")?,
                question: row.try_get("approved_question")?,
                answer: row.try_get("answer")?,
            });
        }
        if !passages.is_empty() {
            return Ok(Some(Prepared {
                assessment: result,
                inference: Some((route.try_get("model")?, passages)),
            }));
        }
    }
    let normalize = |text: &str| {
        text.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    let normalized_question = normalize(question);
    let mut matched = None;
    for row in &rows {
        if mentions_sku(&input, row.try_get("sku")?)
            && normalize(row.try_get("approved_question")?) == normalized_question
        {
            if matched.is_some() {
                return Ok(Some(Prepared::exact(result)));
            }
            matched = Some(row);
        }
    }
    if let Some(row) = matched {
        result.source = Some(Citation {
            id: row.try_get("id")?,
            version: row.try_get("hash")?,
            evidence: None,
        });
        result.answer = Some(row.try_get("answer")?);
        result.decision = "reply";
        result.reason = None;
    }
    Ok(Some(Prepared::exact(result)))
}

#[derive(PartialEq, Serialize)]
pub(crate) struct Prepared {
    pub assessment: Assessment,
    pub inference: Option<(String, Vec<Passage>)>,
}

impl Prepared {
    pub(crate) fn fingerprint(&self) -> sqlx::Result<String> {
        use sha2::{Digest, Sha256};
        let bytes = serde_json::to_vec(self).map_err(|e| sqlx::Error::Encode(Box::new(e)))?;
        Ok(hex::encode(Sha256::digest(bytes)))
    }
    fn exact(assessment: Assessment) -> Self {
        Self {
            assessment,
            inference: None,
        }
    }

    pub async fn generate(&self, question: &str, context: &str) -> super::inference::Outcome {
        let (model, passages) = self.inference.as_ref().expect("semantic preparation");
        super::inference::generate(model, passages, question, context).await
    }

    pub fn finish(mut self, outcome: super::inference::Outcome) -> Assessment {
        match outcome {
            Ok((source, answer)) => {
                self.assessment.answer = Some(answer);
                self.assessment.source = Some(source);
                self.assessment.reason = None;
                self.assessment.decision = "reply";
            }
            Err(reason) => self.assessment.reason = Some(reason),
        }
        self.assessment
    }
}
