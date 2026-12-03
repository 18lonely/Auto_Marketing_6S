//! Decision boundary for the initial, source-backed Messenger reply workflow.

pub mod dispatch;
pub mod admission;
pub mod executor;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Route<'a> {
    pub page: &'a str,
    pub agent: &'a str,
    pub recipient: &'a str,
}

pub struct Source<'a> {
    pub page: &'a str,
    pub agent: &'a str,
    pub version: &'a str,
    pub sku: &'a str,
    pub approved_answer: &'a str,
    pub active: bool,
}

/// Exact identifier lookup for the first baseline. Ambiguous results go to staff.
pub fn lookup<'a>(
    route: Route<'_>,
    question: &str,
    sources: &'a [Source<'a>],
) -> Option<&'a Source<'a>> {
    let mut matches = sources.iter().filter(|s| {
        s.active
            && s.page == route.page
            && s.agent == route.agent
            && mentions_sku(question, s.sku)
    });
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

fn mentions_sku(input: &str, sku: &str) -> bool {
    input.split(|c: char| !c.is_alphanumeric() && c != '-')
        .any(|word| !word.is_empty() && word.eq_ignore_ascii_case(sku))
}

pub enum Proposal<'a> {
    Reply {
        page: &'a str,
        recipient: &'a str,
        source_version: &'a str,
    },
    Handoff,
    Unsupported,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Reply<'a> {
    pub page: &'a str,
    pub recipient: &'a str,
    pub text: &'a str,
    pub source_version: &'a str,
}

/// The caller supplies current route, send permission and retrieved source from trusted state.
pub fn authorize<'a>(
    snapshot: Route<'a>,
    current: Route<'_>,
    can_send: bool,
    source: Option<&'a Source<'a>>,
    proposal: Proposal<'_>,
) -> Option<Reply<'a>> {
    let Proposal::Reply {
        page,
        recipient,
        source_version,
    } = proposal
    else {
        return None;
    };
    let source = source?;
    if !can_send
        || snapshot != current
        || page != current.page
        || recipient != current.recipient
        || !source.active
        || source.page != snapshot.page
        || source.agent != snapshot.agent
        || source.version != source_version
    {
        return None;
    }
    Some(Reply {
        page: snapshot.page,
        recipient: snapshot.recipient,
        text: source.approved_answer,
        source_version: source.version,
    })
}
pub mod inbox;
pub mod recovery;
pub(crate) mod assessment;
mod inference;
pub mod receipts;
