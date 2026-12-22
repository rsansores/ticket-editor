//! [`WrittenTicketDoc`]: a document as it is written, for a response.
//!
//! What a caller may leave out of a document and what a caller can count on
//! finding in one are different contracts. A [`TicketDoc`] read from a request
//! may omit every field that has a default; the same document written back
//! carries all of them. One schema cannot say both, so the second is a type: a
//! request holds `TicketDoc` or [`StrictTicketDoc`], and the response that
//! answers it holds `WrittenTicketDoc`.

use std::ops::Deref;

use serde::Serialize;

use crate::schema::TicketDoc;
use crate::strict::StrictTicketDoc;

/// A [`TicketDoc`] on its way out, with its defaults written out.
///
/// It serializes exactly as the document. With the `utoipa` feature it
/// publishes the written form of the schema (`TicketDocWritten`, `TicketPaperWritten`,
/// …): every field a document always writes is `required`, and only what is
/// left out when unset (a `font`, a `condition`, a band's `source`, and a
/// variable's `max_lines`, `number` and `date_format`) stays optional. A client
/// generated from it needs no fallback for a field that is always there, and
/// can send the document back where a `TicketDoc` or a `StrictTicketDoc` is
/// expected.
///
/// It is only written, never read: a document comes in as one of the other two.
#[derive(Debug, Clone, Serialize)]
#[serde(transparent)]
pub struct WrittenTicketDoc(pub TicketDoc);

impl WrittenTicketDoc {
    /// The document itself.
    pub fn into_inner(self) -> TicketDoc {
        self.0
    }
}

impl Deref for WrittenTicketDoc {
    type Target = TicketDoc;
    fn deref(&self) -> &TicketDoc {
        &self.0
    }
}

impl From<TicketDoc> for WrittenTicketDoc {
    fn from(doc: TicketDoc) -> Self {
        WrittenTicketDoc(doc)
    }
}

impl From<StrictTicketDoc> for WrittenTicketDoc {
    fn from(doc: StrictTicketDoc) -> Self {
        WrittenTicketDoc(doc.0)
    }
}

impl From<WrittenTicketDoc> for TicketDoc {
    fn from(doc: WrittenTicketDoc) -> Self {
        doc.0
    }
}
