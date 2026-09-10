//! Shared person-name helpers.
//!
//! Central home for deriving a person's canonical identity from their
//! names: the preferred name (Birth Name first, else the first name in
//! XML order), plus the display name and people-index sort key built on
//! it. Later steps (family-section labels, timeline people labels) import
//! these helpers instead of re-deriving names.

use crate::model::{Name, Person};

/// The preferred name for a person: the first name whose type is
/// `"Birth Name"`, else the first name in XML order. `None` only for a
/// person with no names at all.
pub(crate) fn preferred_name(person: &Person) -> Option<&Name> {
    person
        .names
        .iter()
        .find(|name| name.name_type.as_deref() == Some("Birth Name"))
        .or_else(|| person.names.first())
}

/// Display name: the preferred name's `display_name`, or the gramps ID
/// when the person has no names.
pub(crate) fn display_name(person: &Person) -> &str {
    preferred_name(person)
        .map(|name| name.display_name.as_str())
        .unwrap_or(&person.gramps_id)
}

/// Sort key for the people index: surname, first name, gramps ID — all
/// case-insensitive, taken from the preferred name.
pub(crate) fn sort_key(person: &Person) -> (String, String, String) {
    let name = preferred_name(person);
    let surname = name
        .and_then(|n| n.surname.as_deref())
        .unwrap_or_default()
        .to_lowercase();
    let first_name = name
        .and_then(|n| n.first_name.as_deref())
        .unwrap_or_default()
        .to_lowercase();
    (surname, first_name, person.gramps_id.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Gender, Person};

    fn name(name_type: Option<&str>, first: &str, surname: &str, display: &str) -> Name {
        Name {
            name_type: name_type.map(str::to_string),
            first_name: Some(first.to_string()),
            surname: Some(surname.to_string()),
            call_name: None,
            suffix: None,
            title: None,
            display_name: display.to_string(),
        }
    }

    fn person_with_names(gramps_id: &str, names: Vec<Name>) -> Person {
        Person {
            handle: "h".into(),
            gramps_id: gramps_id.into(),
            gender: Gender::Unknown,
            names,
            event_refs: vec![],
            child_of: vec![],
            parent_in: vec![],
            note_refs: vec![],
            media_refs: vec![],
        }
    }

    #[test]
    fn preferred_name_prefers_birth_name_over_later_names() {
        let person = person_with_names(
            "I0001",
            vec![
                name(Some("Married Name"), "Hazel", "Meowser", "Hazel Meowser"),
                name(Some("Birth Name"), "Hazel", "Whiskers", "Hazel Whiskers"),
            ],
        );
        assert_eq!(
            preferred_name(&person).unwrap().display_name,
            "Hazel Whiskers"
        );
    }

    #[test]
    fn preferred_name_falls_back_to_first_name_without_birth_name() {
        let person = person_with_names(
            "I0002",
            vec![
                name(Some("Name"), "Tab", "Mittens", "Tab Mittens"),
                name(Some("Married Name"), "Tab", "Furball", "Tab Furball"),
            ],
        );
        assert_eq!(preferred_name(&person).unwrap().display_name, "Tab Mittens");
    }

    #[test]
    fn preferred_name_is_none_without_names() {
        let person = person_with_names("I0003", vec![]);
        assert!(preferred_name(&person).is_none());
        assert_eq!(display_name(&person), "I0003");
    }

    #[test]
    fn sort_key_uses_preferred_name() {
        let person = person_with_names(
            "I0004",
            vec![
                name(Some("Married Name"), "Ann", "Aaaa", "Ann Aaaa"),
                name(Some("Birth Name"), "Ann", "Bbbb", "Ann Bbbb"),
            ],
        );
        assert_eq!(
            sort_key(&person),
            ("bbbb".to_string(), "ann".to_string(), "i0004".to_string())
        );
    }
}
