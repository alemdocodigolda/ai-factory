use super::*;

#[test]
fn skills_hash_exact_bytes() {
    for (bytes, expected) in [
        (
            "",
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
        ),
        (
            "abc",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        ),
    ] {
        assert_eq!(sha256(bytes).unwrap(), expected);
    }
}

#[test]
fn skills_reject_duplicate_ids_and_broken_references() {
    let repeated = [SKILLS, &SKILLS[..1]].concat();
    assert_eq!(
        catalogue(&repeated, REFERENCES),
        Err("ID de skill repetido")
    );
    assert_eq!(catalogue(SKILLS, &[]), Err("Referência de skill em falta"));
    let mut broken = SKILLS.to_vec();
    broken[0].id = UNAVAILABLE[0].0;
    assert_eq!(catalogue(&broken, REFERENCES), Err("ID de skill repetido"));
    broken[0] = Skill {
        instructions: " ",
        ..SKILLS[0]
    };
    assert_eq!(
        catalogue(&broken, REFERENCES),
        Err("Instruções de skill vazias")
    );
}

#[test]
fn skills_reject_changes_to_text_metadata_and_references() {
    let changed = Err("SHA-256 do catálogo de skills inválido");
    let mut edited = SKILLS.to_vec();
    edited[0].instructions = "Alterado";
    assert_eq!(catalogue(&edited, REFERENCES), changed);
    edited[0] = Skill {
        policy: "default=no",
        ..SKILLS[0]
    };
    assert_eq!(catalogue(&edited, REFERENCES), changed);
    let mut references = REFERENCES.to_vec();
    references[0].1 = "Alterada";
    assert_eq!(catalogue(SKILLS, &references), changed);
}

#[test]
fn skills_defaults_require_both_a_portable_entry_and_an_exact_role() {
    for role in ["engineer", "reviewer"] {
        assert_eq!(defaults(role).collect::<Vec<_>>(), ["ponytail", "ub-mode"]);
    }
    assert_eq!(defaults("qa").collect::<Vec<_>>(), ["ub-mode"]);
    for role in ["product", "architect", "security", "release", "engine", ""] {
        assert!(defaults(role).next().is_none());
    }
    let unavailable = Skill {
        policy: "[host-unavailable] default=yes roles=qa",
        ..SKILLS[0]
    };
    assert!(!unavailable.supports("qa"));
}

#[test]
fn pstack_tdd_shares_test_first_rules_and_preserves_both_digests() {
    assert_eq!(
        requirements("pstack/swarm"),
        Some("coordinator,isolated-workers")
    );
    for role in ["qa", "engineer"] {
        let (_, source) = portable(role, "pstack/tdd").unwrap();
        let item = effective(role, "pstack/tdd", true).unwrap();
        assert_eq!(item.shared, Some(source));
        assert_eq!(item.digest, sha256(&item.text).unwrap());
        assert_eq!(item.text.contains("concrete input"), role == "engineer");
        assert!(item.text.contains("adjacent cases"));
        assert!(!item.text.contains("Change the minimum code"));
        let ub = effective(role, "ub-mode", true).unwrap();
        assert!(ub.shared.is_none());
        assert_eq!((ub.text, ub.digest), portable(role, "ub-mode").unwrap());
    }
    assert!(effective("reviewer", "pstack/tdd", true).is_err());
}
