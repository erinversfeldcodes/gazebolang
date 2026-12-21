use super::*;

fn card(english: &str, target_text: &str) -> Card {
    Card {
        english: english.to_string(),
        target_text: target_text.to_string(),
        ..Default::default()
    }
}

fn check(
    cards: &mut Vec<Card>,
    seen: &mut HashMap<String, usize>,
    english: &str,
    target_text: &str,
) -> Option<&'static str> {
    let mut c = card(english, target_text);
    let reason = card_rejection_reason(&mut c, cards, seen);
    if reason.is_none() {
        cards.push(c);
    }
    reason
}

#[test]
fn rejects_an_empty_field() {
    let mut cards = Vec::new();
    let mut seen = HashMap::new();
    assert_eq!(
        check(&mut cards, &mut seen, "", "x"),
        Some("empty or self-referential")
    );
    assert_eq!(
        check(&mut cards, &mut seen, "x", ""),
        Some("empty or self-referential")
    );
}

#[test]
fn rejects_english_eq_target_text_case_insensitively() {
    let mut cards = Vec::new();
    let mut seen = HashMap::new();
    assert_eq!(
        check(&mut cards, &mut seen, "Abandon", "abandon"),
        Some("empty or self-referential")
    );
}

#[test]
fn rejects_a_leftover_tilde_in_either_field() {
    let mut cards = Vec::new();
    let mut seen = HashMap::new();
    assert_eq!(
        check(&mut cards, &mut seen, "abhorrent", "~·rent"),
        Some("unreconstructed ~ left in output")
    );
    assert_eq!(
        check(&mut cards, &mut seen, "~'d", "real translation"),
        Some("unreconstructed ~ left in output")
    );
}

#[test]
fn accepts_a_good_card_and_records_it() {
    let mut cards = Vec::new();
    let mut seen = HashMap::new();
    assert_eq!(check(&mut cards, &mut seen, "abandon", "yeka"), None);
    assert_eq!(cards.len(), 1);
}

#[test]
fn rejects_an_exact_repeat_of_an_already_accepted_card() {
    let mut cards = Vec::new();
    let mut seen = HashMap::new();
    assert_eq!(check(&mut cards, &mut seen, "ablaze", "-vutha"), None);
    assert_eq!(
        check(&mut cards, &mut seen, "ablaze", "-vutha"),
        Some("duplicate of an already-created card")
    );
}

#[test]
fn target_text_is_a_near_duplicate_catches_a_one_character_prefix_variant() {
    assert!(target_text_is_a_near_duplicate(
        "khupha isisu",
        "ukhupha isisu"
    ));
}

#[test]
fn target_text_is_a_near_duplicate_rejects_a_short_stem_inside_an_unrelated_longer_phrase() {
    assert!(!target_text_is_a_near_duplicate(
        "kho",
        "kukho iinyoka ezininzi"
    ));
}

#[test]
fn rejects_a_near_duplicate_target_text_under_the_same_english() {
    let mut cards = Vec::new();
    let mut seen = HashMap::new();
    assert_eq!(check(&mut cards, &mut seen, "abort", "khupha isisu"), None);
    assert_eq!(
        check(&mut cards, &mut seen, "abort", "ukhupha isisu"),
        Some("duplicate of an already-created card")
    );
    assert_eq!(cards.len(), 1);
}

#[test]
fn keeps_a_near_duplicate_target_text_under_a_different_english() {
    let mut cards = Vec::new();
    let mut seen = HashMap::new();
    assert_eq!(check(&mut cards, &mut seen, "abort", "khupha isisu"), None);
    assert_eq!(
        check(&mut cards, &mut seen, "aborted fetus", "isisu esiphumileyo"),
        None
    );
    assert_eq!(cards.len(), 2);
}

#[test]
fn treats_the_duplicate_check_case_insensitively() {
    let mut cards = Vec::new();
    let mut seen = HashMap::new();
    assert_eq!(check(&mut cards, &mut seen, "Ablaze", "-vutha"), None);
    assert_eq!(
        check(&mut cards, &mut seen, "ablaze", "-VUTHA"),
        Some("duplicate of an already-created card")
    );
}

#[test]
fn rejects_self_reference_hidden_behind_a_leading_hyphen() {
    let mut cards = Vec::new();
    let mut seen = HashMap::new();
    assert_eq!(
        check(&mut cards, &mut seen, "the nqa", "-the nqa"),
        Some("empty or self-referential")
    );
}

#[test]
fn rejects_a_duplicate_hidden_behind_parens_and_a_leading_hyphen() {
    let mut cards = Vec::new();
    let mut seen = HashMap::new();
    assert_eq!(
        check(&mut cards, &mut seen, "ablaze (with)", "-khazimla"),
        None
    );
    assert_eq!(
        check(&mut cards, &mut seen, "ablaze with", "khazimla"),
        Some("duplicate of an already-created card")
    );
}

#[test]
fn rejects_a_duplicate_hidden_behind_a_redundant_pos_tag() {
    let mut cards = Vec::new();
    let mut seen = HashMap::new();
    assert_eq!(check(&mut cards, &mut seen, "abhor", "-thiya"), None);
    assert_eq!(
        check(&mut cards, &mut seen, "abhor (verb)", "thiya"),
        Some("duplicate of an already-created card")
    );
}

#[test]
fn a_qualifying_parenthetical_is_treated_as_the_same_card_with_the_qualifier_moved_to_notes() {
    let mut cards = Vec::new();
    let mut seen = HashMap::new();
    assert_eq!(check(&mut cards, &mut seen, "ablaze", "-vutha"), None);
    assert_eq!(
        check(&mut cards, &mut seen, "ablaze (excited)", "-vutha"),
        Some("duplicate of an already-created card")
    );
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].english, "ablaze");
    assert_eq!(cards[0].notes, "excited");
}

#[test]
fn the_qualifier_is_moved_to_notes_even_on_a_cards_first_occurrence() {
    let mut cards = Vec::new();
    let mut seen = HashMap::new();
    assert_eq!(
        check(
            &mut cards,
            &mut seen,
            "abate (of wind, storm, pain)",
            "-damba"
        ),
        None
    );
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].english, "abate");
    assert_eq!(cards[0].notes, "of wind, storm, pain");
}

#[test]
fn a_differently_worded_qualifier_on_a_later_duplicate_is_folded_into_the_kept_cards_notes() {
    let mut cards = Vec::new();
    let mut seen = HashMap::new();
    assert_eq!(
        check(&mut cards, &mut seen, "abate (of floods)", "wutha"),
        None
    );
    assert_eq!(
        check(&mut cards, &mut seen, "abate (floods)", "wutha"),
        Some("duplicate of an already-created card")
    );
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].english, "abate");
    assert_eq!(cards[0].notes, "of floods; floods");
}

#[test]
fn a_bare_occurrence_after_a_qualified_one_adds_nothing_further_to_notes() {
    let mut cards = Vec::new();
    let mut seen = HashMap::new();
    assert_eq!(
        check(
            &mut cards,
            &mut seen,
            "abate (of wind, storm, pain)",
            "-damba"
        ),
        None
    );
    assert_eq!(
        check(&mut cards, &mut seen, "abate", "damba"),
        Some("duplicate of an already-created card")
    );
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].notes, "of wind, storm, pain");
}

#[test]
fn rejects_a_card_whose_english_is_just_a_stray_function_word() {
    let mut cards = Vec::new();
    let mut seen = HashMap::new();
    assert_eq!(
        check(&mut cards, &mut seen, "with", "khazimla"),
        Some("english is just a stray function word, not a real card")
    );
}

fn item(label: &str, source_excerpt: &str) -> Item {
    Item {
        label: label.to_string(),
        source_excerpt: source_excerpt.to_string(),
    }
}

#[test]
fn short_entries_are_not_chunked() {
    assert_eq!(split_into_overlapping_chunks("abode, n. ikhaya."), None);
}

#[test]
fn marker_count_matches_abuse_real_sense_count_conservatively() {
    let raw_entry = "abuse, vt. (of authority, confidence, etc.) -sebenzisa kakubi; \
        (in words) -thuka, -tshabisa; (old use) -phatha kakubi; ~, n. ukusebenzisa \
        kakubi; impatho embi (im- iim-); isithuko, isinyeliso; abusive, adj. \
        -nyelisa(yo); abusively, adv. ngokunyelisayo.";
    assert_eq!(marker_based_minimum_item_count(raw_entry), 5);
}

#[test]
fn marker_count_never_overestimates_abode_which_has_no_semicolons_at_all() {
    let raw_entry = "abode, n. (old or liter. use) ikhaya (ili- ama-), umzi, \
        indlu (in- izin-).";
    assert_eq!(marker_based_minimum_item_count(raw_entry), 0);
}

#[test]
fn marker_count_is_zero_for_a_single_clause_entry() {
    assert_eq!(marker_based_minimum_item_count("abscess, n. ithumba."), 0);
}

#[test]
fn splits_the_real_about_prep_entry_without_cutting_any_sense_in_half() {
    let raw_entry = "about, prep. (with verbs of movement) apha naphaya (plus \
        locative); eg. he was walking ~ the town; wayehamba-hamba apha naphaya \
        edolphini; (indicating position or state) alpha naphaya (plus locative); \
        eg. books are lying ~ her room: kukho iincwadi apha naphaya egumbini \
        lakhe; (near to) kufuphi na-; (expressing 'concerning, regarding, in \
        connection with') nga-; eg. he does not care ~ his clothes: \
        akazikha-thazi ngempahla yakhe; what are you talking ~?: nithetha \
        ngantoni?; go/set ~ something: -enza.";
    let (first_half, second_half) = split_into_overlapping_chunks(raw_entry).unwrap();
    assert!(first_half.contains("(with verbs of movement) apha naphaya (plus locative)"));
    assert!(first_half.contains("he was walking ~ the town"));
    assert!(second_half.contains("(near to) kufuphi na-"));
    assert!(second_half.contains("go/set ~ something: -enza."));
    assert!(first_half.len() + second_half.len() > raw_entry.len());
}

#[test]
fn split_into_overlapping_chunks_never_panics_on_short_or_delimiter_free_long_text() {
    assert_eq!(split_into_overlapping_chunks(""), None);
    let no_semicolons = "a".repeat(400);
    assert_eq!(split_into_overlapping_chunks(&no_semicolons), None);
}

#[test]
fn split_into_overlapping_chunks_is_safe_on_multi_byte_utf8_near_the_midpoint() {
    let raw_entry = format!(
        "abbé, n. {}; eg. umfundisi waseFransi ~·té: something; {}",
        "x".repeat(140),
        "y".repeat(160)
    );
    let result = split_into_overlapping_chunks(&raw_entry);
    assert!(result.is_some());
}

#[test]
fn rejects_an_enumerated_item_whose_label_is_copied_from_its_own_excerpt() {
    assert!(!label_is_not_copied_from_its_own_excerpt(&item(
        "ngequbuliso (noun)",
        "ngequbuliso, ngebhaqo"
    )));
}

#[test]
fn accepts_an_enumerated_item_with_a_real_english_label() {
    assert!(label_is_not_copied_from_its_own_excerpt(&item(
        "abruptness (noun)",
        "~ness, n."
    )));
    assert!(label_is_not_copied_from_its_own_excerpt(&item(
        "abruptly (adv.)",
        "~-ly, adv. krwada"
    )));
}

#[test]
fn label_check_leaves_a_short_label_alone_to_avoid_coincidental_overlap() {
    assert!(label_is_not_copied_from_its_own_excerpt(&item(
        "it (pronoun)",
        "it was late"
    )));
}

#[test]
fn detects_the_real_ngequbuliso_reuse_across_two_different_senses() {
    let already_accepted = vec![card("abruptly", "ngequbuliso")];
    let bogus = card("abruptness", "ngequbuliso");
    assert!(target_text_reused_from_a_different_sense(
        &bogus,
        &already_accepted
    ));
}

#[test]
fn a_unique_translation_is_not_flagged_as_reused() {
    let already_accepted = vec![card("accelerate", "khawulezisa")];
    let legit = card("accelerator", "umcephe");
    assert!(!target_text_reused_from_a_different_sense(
        &legit,
        &already_accepted
    ));
}

#[test]
fn an_exact_repeat_of_the_same_card_is_not_flagged_as_reused() {
    let already_accepted = vec![card("abrupt", "krwada")];
    let repeat = card("abrupt", "krwada");
    assert!(!target_text_reused_from_a_different_sense(
        &repeat,
        &already_accepted
    ));
}

#[test]
fn an_empty_target_text_is_not_flagged_as_reused() {
    let already_accepted = vec![card("abruptly", "")];
    let other = card("abruptness", "");
    assert!(!target_text_reused_from_a_different_sense(
        &other,
        &already_accepted
    ));
}

#[test]
fn reuse_in_an_unrelated_earlier_entry_is_not_flagged() {
    let other_entrys_cards: Vec<Card> = vec![];
    let card_here = card("abruptness", "ngequbuliso");
    assert!(!target_text_reused_from_a_different_sense(
        &card_here,
        &other_entrys_cards
    ));
}

proptest::proptest! {
    #[test]
    fn normalize_for_comparison_is_idempotent(s in ".*") {
        let once = normalize_for_comparison(&s);
        let twice = normalize_for_comparison(&once);
        proptest::prop_assert_eq!(once, twice);
    }
    #[test]
    fn normalize_for_comparison_never_panics(s in ".*") {
        let _ = normalize_for_comparison(&s);
    }

    #[test]
    fn accepting_a_card_then_rechecking_it_always_reports_a_duplicate(
        english in "[a-zA-Z]{2,10}",
        target_text in "[a-zA-Z]{2,10}",
    ) {
        proptest::prop_assume!(english.to_lowercase() != target_text.to_lowercase());
        proptest::prop_assume!(!TRIVIAL_FRAGMENT_LABELS.contains(&english.to_lowercase().as_str()));
        let mut cards = Vec::new();
        let mut seen = HashMap::new();
        proptest::prop_assert_eq!(check(&mut cards, &mut seen, &english, &target_text), None);
        proptest::prop_assert_eq!(
            check(&mut cards, &mut seen, &english, &target_text),
            Some("duplicate of an already-created card")
        );
    }
}
