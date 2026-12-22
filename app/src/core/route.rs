//! The routing table: which features hear a [`Note`], in which order (FR-008, research R8). One
//! pure function, so every flow between features can be read in one place and is tested.

use super::{Msg, Note};

/// The messages `note` becomes, in the order the listeners get them.
pub fn route(note: Note) -> Vec<Msg> {
    match note {
        #[cfg(test)]
        Note::Probe(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_probe_reaches_no_feature() {
        assert!(route(Note::Probe(1)).is_empty());
    }
}
