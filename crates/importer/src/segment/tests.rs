use super::*;

fn entry(headword: &str, raw_entry: &str) -> Entry {
    Entry {
        headword: headword.to_string(),
        raw_entry: raw_entry.to_string(),
    }
}

#[test]
fn cap_total_pixels_leaves_a_small_image_unchanged() {
    let img = DynamicImage::new_rgb8(100, 200);
    let capped = cap_total_pixels(img, 1_000_000);
    assert_eq!((capped.width(), capped.height()), (100, 200));
}

#[test]
fn cap_total_pixels_downscales_an_oversized_image_preserving_aspect_ratio() {
    let img = DynamicImage::new_rgb8(2000, 4000); // 8,000,000 px, 1:2 ratio
    let capped = cap_total_pixels(img, 2_000_000);
    let total = u64::from(capped.width()) * u64::from(capped.height());
    assert!(total <= 2_000_000, "capped total was {total}");
    // Aspect ratio preserved (within integer rounding).
    assert!((f64::from(capped.height()) / f64::from(capped.width()) - 2.0).abs() < 0.01);
}

#[test]
fn drop_leading_duplicate_headword_drops_only_the_first_of_a_leading_pair() {
    // Real run: a page's own first entry for "abscess" carried the
    // missing tail of the previous page's "abrupt" entry, mislabeled,
    // immediately followed by a correctly-labeled "abscess".
    let entries = vec![
        entry("abscess", "ubukrwada; iqubuliso (ili-ama-); ubuqengqelezi."),
        entry("abscess", "n. ithumba (ili- ama-)."),
        entry("abscond", "..."),
    ];
    let result = drop_leading_duplicate_headword(entries);
    assert_eq!(
        result.iter().map(|e| &e.headword).collect::<Vec<_>>(),
        ["abscess", "abscond"]
    );
    assert_eq!(result[0].raw_entry, "n. ithumba (ili- ama-).");
}

#[test]
fn drop_leading_duplicate_headword_leaves_a_page_without_a_leading_duplicate_unchanged() {
    let entries = vec![entry("abode", "..."), entry("abolish", "...")];
    let result = drop_leading_duplicate_headword(entries);
    assert_eq!(
        result.iter().map(|e| &e.headword).collect::<Vec<_>>(),
        ["abode", "abolish"]
    );
}

#[test]
fn merge_leading_parenthetical_continuations_folds_a_dangling_fragment_into_the_previous_entry() {
    let entries = vec![
        entry(
            "abet",
            "vt. (legal: help somebody in doing wrong) -ncedisa ekwenzeni ububi;",
        ),
        entry(
            "aboard",
            "(encourage vice, crime) -khuthaza/-thele-kisa okungendawo.",
        ),
        entry("abeyance", "n. ukumiswa, ukuxhonywa."),
    ];
    let result = merge_leading_parenthetical_continuations(entries);
    assert_eq!(
        result.iter().map(|e| &e.headword).collect::<Vec<_>>(),
        ["abet", "abeyance"]
    );
    assert_eq!(
        result[0].raw_entry,
        "vt. (legal: help somebody in doing wrong) -ncedisa ekwenzeni ububi; \
         (encourage vice, crime) -khuthaza/-thele-kisa okungendawo."
    );
}

#[test]
fn merge_leading_parenthetical_continuations_leaves_ordinary_entries_unchanged() {
    let entries = vec![
        entry("abode", "n. ikhaya."),
        entry("abolish", "vt. -bhangisa."),
    ];
    let result = merge_leading_parenthetical_continuations(entries.clone());
    assert_eq!(result, entries);
}

#[test]
fn merge_leading_parenthetical_continuations_leaves_a_leading_fragment_with_nothing_before_it_alone()
 {
    let entries = vec![
        entry("aboard", "(stray fragment)"),
        entry("abode", "n. ikhaya."),
    ];
    let result = merge_leading_parenthetical_continuations(entries.clone());
    assert_eq!(result, entries);
}

#[test]
fn merge_entries_with_no_terminal_punctuation_folds_a_cut_off_entry_into_the_next_one() {
    let entries = vec![
        entry("abstruse", "..."),
        entry("absurd", "adj. (unreasonable) -ngafanele"),
        entry(
            "accelerate",
            "kanga; (foolish, ridiculous) -nobudenge; ~-ity, n. ubudenge.",
        ),
        entry("abundant", "..."),
    ];
    let result = merge_entries_with_no_terminal_punctuation(entries);
    assert_eq!(
        result.iter().map(|e| &e.headword).collect::<Vec<_>>(),
        ["abstruse", "absurd", "abundant"]
    );
    assert_eq!(
        result[1].raw_entry,
        "adj. (unreasonable) -ngafanele kanga; (foolish, ridiculous) -nobudenge; \
         ~-ity, n. ubudenge."
    );
}

#[test]
fn merge_entries_with_no_terminal_punctuation_leaves_ordinary_entries_unchanged() {
    let entries = vec![
        entry("abode", "n. ikhaya."),
        entry("abolish", "vt. -bhangisa."),
    ];
    let result = merge_entries_with_no_terminal_punctuation(entries.clone());
    assert_eq!(result, entries);
}

#[test]
fn merge_entries_with_no_terminal_punctuation_leaves_a_dangling_last_entry_alone() {
    let entries = vec![
        entry("abode", "n. ikhaya."),
        entry("abolish", "vt. -bhangisa, -shenx"),
    ];
    let result = merge_entries_with_no_terminal_punctuation(entries.clone());
    assert_eq!(result, entries);
}

#[test]
fn truncated_entry_indices_finds_entries_with_nothing_left_to_merge() {
    let entries = vec![
        entry("abode", "n. ikhaya."),
        entry("abolish", "vt. -bhangisa, -shenx"),
        entry("abominate", "vt. -cekisa"),
    ];
    assert_eq!(truncated_entry_indices(&entries), vec![1, 2]);
}

#[test]
fn truncated_entry_indices_is_empty_when_every_entry_is_complete() {
    let entries = vec![entry("abode", "n. ikhaya."), entry("abolish", "vt.;")];
    assert_eq!(truncated_entry_indices(&entries), Vec::<usize>::new());
}

#[test]
fn headword_order_anomalies_flags_the_real_accelerate_case() {
    let entries = vec![
        entry("absurd", "..."),
        entry("accelerate", "..."),
        entry("abundant", "..."),
    ];
    assert_eq!(headword_order_anomalies(&entries), vec![2]);
}

#[test]
fn headword_order_anomalies_allows_a_headword_repeated_for_a_distinct_sense() {
    let entries = vec![
        entry("about", "first sense"),
        entry("about", "second sense"),
        entry("about", "third sense"),
        entry("above", "..."),
    ];
    assert_eq!(headword_order_anomalies(&entries), Vec::<usize>::new());
}

#[test]
fn headword_order_anomalies_is_diacritic_insensitive() {
    let entries = vec![entry("abbé", "..."), entry("abbess", "...")];
    assert_eq!(headword_order_anomalies(&entries), Vec::<usize>::new());
}

#[test]
fn crop_column_splits_the_image_in_half_with_no_gap_or_overlap() {
    let img = DynamicImage::new_rgb8(1000, 2000);
    let left = crop_column(&img, true);
    let right = crop_column(&img, false);
    assert_eq!(left.height(), 2000);
    assert_eq!(right.height(), 2000);
    assert_eq!(left.width() + right.width(), 1000);
    assert_eq!(left.width(), 500);
}

#[test]
fn crop_band_fraction_extracts_the_requested_slice_of_the_height() {
    let img = DynamicImage::new_rgb8(100, 1000);
    let band = crop_band_fraction(&img, 0.15, 0.45);
    assert_eq!(band.height(), 300);
    assert_eq!(band.width(), 100);
}

#[test]
fn crop_band_fraction_never_panics_when_fractions_are_reversed() {
    let img = DynamicImage::new_rgb8(100, 1000);
    let band = crop_band_fraction(&img, 0.9, 0.1);
    assert!(band.height() >= 1);
}

#[test]
fn continuation_crop_stops_at_a_different_real_headword() {
    let page_entries = vec![
        entry("about", "..."),
        entry("above", "adv. (at a higher point...)"),
    ];
    assert!(continuation_crop_moved_past_target(
        &page_entries,
        "about",
        "above"
    ));
}

#[test]
fn continuation_crop_keeps_going_on_an_unanchored_pseudo_headword() {
    let page_entries = vec![entry("about", "...")];
    assert!(!continuation_crop_moved_past_target(
        &page_entries,
        "about",
        "apha"
    ));
}

#[test]
fn continuation_crop_keeps_going_when_it_repeats_the_target_headword() {
    let page_entries = vec![entry("about", "...")];
    assert!(!continuation_crop_moved_past_target(
        &page_entries,
        "about",
        "About"
    ));
}

#[test]
fn raw_last_entry_is_unanchored_detects_the_real_about_prep_case() {
    let page_entries = vec![entry("about", "..."), entry("above", "...")];
    let boundary_entries = vec![
        entry("about", "..."),
        entry("apha", "naphaya egumbini lakhe;"),
    ];
    assert!(raw_last_entry_is_unanchored(
        &page_entries,
        &boundary_entries
    ));
}

#[test]
fn raw_last_entry_is_unanchored_is_false_when_the_crop_ends_on_a_real_headword() {
    let page_entries = vec![entry("about", "..."), entry("above", "...")];
    let boundary_entries = vec![entry("about", "..."), entry("above", "...")];
    assert!(!raw_last_entry_is_unanchored(
        &page_entries,
        &boundary_entries
    ));
}

#[test]
fn raw_last_entry_is_unanchored_is_false_when_boundary_entries_is_empty() {
    let page_entries = vec![entry("about", "...")];
    assert!(!raw_last_entry_is_unanchored(&page_entries, &[]));
}

#[test]
fn column_boundary_fix_replaces_a_corrupted_pair_with_the_crops_own_reading() {
    let page_entries = vec![
        entry("abstruse", "..."),
        entry("absurd", "(unreasonable) -ngafanele-"),
        entry("kanga", "(foolish, ridiculous) -nobudenge;"),
        entry("abundant", "..."),
    ];
    let boundary_entries = vec![entry(
        "absurd",
        "(unreasonable) -ngafanele-kanga; (foolish, ridiculous) -nobudenge;",
    )];
    let fixed = apply_column_boundary_fix(page_entries, &boundary_entries);
    assert_eq!(
        fixed.iter().map(|e| &e.headword).collect::<Vec<_>>(),
        ["abstruse", "absurd", "abundant"]
    );
    assert_eq!(
        fixed[1].raw_entry,
        "(unreasonable) -ngafanele-kanga; (foolish, ridiculous) -nobudenge;"
    );
}

#[test]
fn column_boundary_fix_extends_past_the_minimum_window_to_cover_everything_the_crop_also_found() {
    let page_entries = vec![
        entry("abdomen", "..."),
        entry("abduct", "..."),
        entry("aberration", "..."),
        entry("abet", "..."),
        entry("(encourage vice, crime)", "garbage"),
        entry("abeyance", "..."),
        entry("abhor", "..."),
        entry("abide", "..."),
        entry("abject", "real, unrelated"),
        entry("abjure", "real, unrelated"),
        entry("aboard", "later distinct sense"),
    ];
    let boundary_entries = vec![
        entry("abduct", "..."),
        entry("aberration", "..."),
        entry("abet", "..."),
        entry("aboard", "correct, early sense"),
        entry("abeyance", "..."),
        entry("abhor", "..."),
        entry("abide", "..."),
    ];
    let fixed = apply_column_boundary_fix(page_entries, &boundary_entries);
    assert_eq!(
        fixed.iter().map(|e| &e.headword).collect::<Vec<_>>(),
        [
            "abdomen",
            "abduct",
            "aberration",
            "abet",
            "aboard",
            "abeyance",
            "abhor",
            "abide",
            "abject",
            "abjure",
            "aboard",
        ]
    );
    assert_eq!(fixed[4].raw_entry, "correct, early sense");
    assert_eq!(fixed[8].raw_entry, "real, unrelated");
    assert_eq!(fixed[9].raw_entry, "real, unrelated");
    assert_eq!(fixed[10].raw_entry, "later distinct sense");
}

#[test]
fn column_boundary_fix_skips_a_hallucinated_leading_pseudo_headword_in_the_crop() {
    let page_entries = vec![
        entry("about", "earlier, unrelated sense"),
        entry("about", "(with verbs of movement) ... ~·face, vi. -jika."),
        entry("about", "prep. (with verbs of movement) ... kukho iincwadi"),
        entry("above", "adv. (at a higher point...)"),
    ];
    let boundary_entries = vec![
        entry("ezininzi", "stray continuation of the previous entry"),
        entry("about", "prep. (with verbs of movement) ... kukho iincwadi"),
        entry("apha", "naphaya egumbini lakhe; (near to) kufuphi na-;"),
    ];
    let fixed = apply_column_boundary_fix(page_entries, &boundary_entries);
    assert_eq!(
        fixed.iter().map(|e| &e.headword).collect::<Vec<_>>(),
        ["about", "about", "about", "above"]
    );
    assert_eq!(
        fixed[2].raw_entry,
        "prep. (with verbs of movement) ... kukho iincwadi naphaya egumbini lakhe; (near to) kufuphi na-;"
    );
}

#[test]
fn column_boundary_fix_matches_the_last_occurrence_of_a_repeated_headword_not_the_first() {
    let page_entries = vec![
        entry("about", "first, unrelated sense"),
        entry("about", "second, unrelated sense"),
        entry("about", "truncated at the column break"),
        entry("above", "..."),
    ];
    let boundary_entries = vec![
        entry("about", "complete, from the crop"),
        entry("above", "also confirmed by the crop"),
    ];
    let fixed = apply_column_boundary_fix(page_entries, &boundary_entries);
    assert_eq!(
        fixed.iter().map(|e| &e.headword).collect::<Vec<_>>(),
        ["about", "about", "about", "above"]
    );
    assert_eq!(fixed[0].raw_entry, "first, unrelated sense");
    assert_eq!(fixed[1].raw_entry, "second, unrelated sense");
    assert_eq!(fixed[2].raw_entry, "complete, from the crop");
    assert_eq!(fixed[3].raw_entry, "also confirmed by the crop");
}

#[test]
fn column_boundary_fix_leaves_page_entries_untouched_when_the_crop_found_nothing_matching() {
    let page_entries = vec![entry("abode", "...")];
    let boundary_entries = vec![entry("zebra", "...")];
    let fixed = apply_column_boundary_fix(page_entries, &boundary_entries);
    assert_eq!(
        fixed.iter().map(|e| &e.headword).collect::<Vec<_>>(),
        ["abode"]
    );
}

#[test]
fn boundary_fix_to_previous_page_tail_replaces_a_truncated_last_entry() {
    let accumulated = vec![
        entry("abroad", "..."),
        entry("abrupt", "adj. ... ~ness, n."),
    ];
    let boundary_entries = vec![
        entry("about", "..."),
        entry("abrupt", "adj. ... ~ness, n. ubudenge."),
    ];
    let fixed = apply_boundary_fix_to_previous_page_tail(accumulated, &boundary_entries);
    assert_eq!(
        fixed.iter().map(|e| &e.headword).collect::<Vec<_>>(),
        ["abroad", "abrupt"]
    );
    assert_eq!(fixed[1].raw_entry, "adj. ... ~ness, n. ubudenge.");
}

#[test]
fn boundary_fix_to_previous_page_tail_leaves_it_unchanged_when_no_match_is_found() {
    let accumulated = vec![entry("abroad", "..."), entry("abrupt", "...")];
    let boundary_entries = vec![entry("zebra", "...")];
    let fixed = apply_boundary_fix_to_previous_page_tail(accumulated, &boundary_entries);
    assert_eq!(
        fixed.iter().map(|e| &e.headword).collect::<Vec<_>>(),
        ["abroad", "abrupt"]
    );
    assert_eq!(fixed[1].raw_entry, "...");
}

#[test]
fn column_boundary_fix_is_a_no_op_when_the_crop_found_nothing() {
    let page_entries = vec![entry("abode", "...")];
    let fixed = apply_column_boundary_fix(page_entries, &[]);
    assert_eq!(
        fixed.iter().map(|e| &e.headword).collect::<Vec<_>>(),
        ["abode"]
    );
}

#[test]
fn page_sort_key_prefers_the_second_entry_over_a_runover_first_entry() {
    let entries = vec![
        entry("(encourage vice, crime)", "orphaned continuation text"),
        entry("abeyance", "..."),
        entry("abhor", "..."),
    ];
    assert_eq!(page_sort_key(&entries).as_deref(), Some("abeyance"));
}

#[test]
fn page_sort_key_falls_back_to_the_first_entry_when_theres_only_one() {
    let entries = vec![entry("abode", "...")];
    assert_eq!(page_sort_key(&entries).as_deref(), Some("abode"));
}

#[test]
fn page_sort_key_is_none_for_a_page_with_no_entries() {
    assert_eq!(page_sort_key(&[]), None);
}

#[test]
fn appends_everything_when_accumulated_is_empty() {
    let mut accumulated = Vec::new();
    append_after_overlap(
        &mut accumulated,
        vec![entry("abode", "..."), entry("abolish", "...")],
    );
    assert_eq!(
        accumulated.iter().map(|e| &e.headword).collect::<Vec<_>>(),
        ["abode", "abolish"]
    );
}

#[test]
fn skips_the_redundant_overlap_and_appends_only_whats_new() {
    let mut accumulated = vec![
        entry("abode", "..."),
        entry("abolish", "..."),
        entry("abominate", "..."),
    ];
    append_after_overlap(
        &mut accumulated,
        vec![
            entry("abominate", "..."),
            entry("aboriginal", "..."),
            entry("aborigines", "..."),
        ],
    );
    assert_eq!(
        accumulated.iter().map(|e| &e.headword).collect::<Vec<_>>(),
        ["abode", "abolish", "abominate", "aboriginal", "aborigines"]
    );
}

#[test]
fn matches_headwords_case_insensitively() {
    let mut accumulated = vec![entry("Abode", "...")];
    append_after_overlap(
        &mut accumulated,
        vec![entry("abode", "..."), entry("abolish", "...")],
    );
    assert_eq!(
        accumulated.iter().map(|e| &e.headword).collect::<Vec<_>>(),
        ["Abode", "abolish"]
    );
}

#[test]
fn appends_everything_rather_than_drop_content_when_no_overlap_is_found() {
    let mut accumulated = vec![entry("abode", "...")];
    append_after_overlap(&mut accumulated, vec![entry("zebra", "...")]);
    assert_eq!(
        accumulated.iter().map(|e| &e.headword).collect::<Vec<_>>(),
        ["abode", "zebra"]
    );
}

#[test]
fn ignores_a_distant_coincidental_match_instead_of_dropping_everything_before_it() {
    let mut accumulated = vec![entry("absurd", "...")];
    append_after_overlap(
        &mut accumulated,
        vec![
            entry("abscess", "..."),
            entry("abscond", "..."),
            entry("absent", "..."),
            entry("absinthe", "..."),
            entry("absolute", "..."),
            entry("absolve", "..."),
            entry("abstain", "..."),
            entry("abstemious", "..."),
            entry("abstract", "..."),
            entry("abstruse", "..."),
            entry("absurd", "..."),
            entry("accelerate", "..."),
        ],
    );
    assert_eq!(
        accumulated.iter().map(|e| &e.headword).collect::<Vec<_>>(),
        [
            "absurd",
            "abscess",
            "abscond",
            "absent",
            "absinthe",
            "absolute",
            "absolve",
            "abstain",
            "abstemious",
            "abstract",
            "abstruse",
            "absurd",
            "accelerate",
        ]
    );
}

fn entries_from(headwords: &[String]) -> Vec<Entry> {
    headwords.iter().map(|h| entry(h, "x")).collect()
}

fn headwords_of(entries: &[Entry]) -> Vec<String> {
    entries.iter().map(|e| e.headword.clone()).collect()
}

proptest::proptest! {
    #[test]
    fn append_after_overlap_never_touches_the_existing_prefix(
        accumulated_headwords in proptest::collection::vec("[a-z]{1,6}", 0..8),
        new_headwords in proptest::collection::vec("[a-z]{1,6}", 0..8),
    ) {
        let mut accumulated = entries_from(&accumulated_headwords);
        let original_len = accumulated.len();
        let new_entries = entries_from(&new_headwords);
        append_after_overlap(&mut accumulated, new_entries);
        proptest::prop_assert!(accumulated.len() >= original_len);
        proptest::prop_assert_eq!(&headwords_of(&accumulated[..original_len]), &accumulated_headwords);
    }

    #[test]
    fn append_after_overlap_with_empty_accumulated_copies_new_entries_verbatim(
        new_headwords in proptest::collection::vec("[a-z]{1,6}", 0..8),
    ) {
        let mut accumulated: Vec<Entry> = Vec::new();
        let new_entries = entries_from(&new_headwords);
        append_after_overlap(&mut accumulated, new_entries);
        proptest::prop_assert_eq!(headwords_of(&accumulated), new_headwords);
    }

    #[test]
    fn column_boundary_fix_is_a_no_op_when_boundary_entries_is_empty(
        page_headwords in proptest::collection::vec("[a-z]{1,6}", 0..8),
    ) {
        let page_entries = entries_from(&page_headwords);
        let result = apply_column_boundary_fix(page_entries, &[]);
        proptest::prop_assert_eq!(headwords_of(&result), page_headwords);
    }

    #[test]
    fn column_boundary_fix_is_a_no_op_when_no_match_is_found(
        page_headwords in proptest::collection::vec("[a-z]{1,6}", 0..8),
        boundary_headwords in proptest::collection::vec("[a-z]{1,6}", 1..5),
    ) {
        proptest::prop_assume!(
            !boundary_headwords.iter().any(|b|
                page_headwords.iter().any(|h| h.eq_ignore_ascii_case(b))
            )
        );
        let page_entries = entries_from(&page_headwords);
        let boundary_entries = entries_from(&boundary_headwords);
        let result = apply_column_boundary_fix(page_entries, &boundary_entries);
        proptest::prop_assert_eq!(headwords_of(&result), page_headwords);
    }

    #[test]
    fn column_boundary_fix_preserves_everything_before_the_match(
        before_headwords in proptest::collection::vec("[a-z]{1,6}", 0..4),
        match_headword in "[a-z]{1,6}",
        after_headwords in proptest::collection::vec("[a-z]{1,6}", 0..4),
        boundary_rest in proptest::collection::vec("[a-z]{1,6}", 0..3),
    ) {
        proptest::prop_assume!(
            !before_headwords.iter().any(|h| h.eq_ignore_ascii_case(&match_headword))
        );
        let mut page_entries = entries_from(&before_headwords);
        page_entries.push(entry(&match_headword, "x"));
        page_entries.extend(entries_from(&after_headwords));

        let mut boundary_entries = vec![entry(&match_headword, "y")];
        boundary_entries.extend(entries_from(&boundary_rest));

        let before_len = before_headwords.len();
        let result = apply_column_boundary_fix(page_entries, &boundary_entries);
        proptest::prop_assert!(result.len() >= before_len);
        proptest::prop_assert_eq!(headwords_of(&result[..before_len]), before_headwords);
    }

    #[test]
    fn boundary_fix_to_previous_page_tail_never_changes_length(
        accumulated_headwords in proptest::collection::vec("[a-z]{1,6}", 0..8),
        boundary_headwords in proptest::collection::vec("[a-z]{1,6}", 0..8),
    ) {
        let accumulated = entries_from(&accumulated_headwords);
        let original_len = accumulated.len();
        let boundary_entries = entries_from(&boundary_headwords);
        let result = apply_boundary_fix_to_previous_page_tail(accumulated, &boundary_entries);
        proptest::prop_assert_eq!(result.len(), original_len);
    }

    #[test]
    fn boundary_fix_to_previous_page_tail_is_a_no_op_when_no_match_is_found(
        accumulated_headwords in proptest::collection::vec("[a-z]{1,6}", 1..8),
        boundary_headwords in proptest::collection::vec("[a-z]{1,6}", 0..8),
    ) {
        let last_headword = accumulated_headwords.last().unwrap().clone();
        proptest::prop_assume!(
            !boundary_headwords.iter().any(|h| h.eq_ignore_ascii_case(&last_headword))
        );
        let accumulated = entries_from(&accumulated_headwords);
        let boundary_entries = entries_from(&boundary_headwords);
        let result = apply_boundary_fix_to_previous_page_tail(accumulated, &boundary_entries);
        proptest::prop_assert_eq!(headwords_of(&result), accumulated_headwords);
    }

    #[test]
    fn drop_leading_duplicate_headword_removes_at_most_the_first_entry(
        headwords in proptest::collection::vec("[a-z]{1,6}", 0..8),
    ) {
        let entries = entries_from(&headwords);
        let original_len = entries.len();
        let result = drop_leading_duplicate_headword(entries);
        proptest::prop_assert!(result.len() == original_len || result.len() + 1 == original_len);
        if result.len() + 1 == original_len {
            proptest::prop_assert_eq!(headwords_of(&result), &headwords[1..]);
        } else {
            proptest::prop_assert_eq!(headwords_of(&result), headwords);
        }
    }

    #[test]
    fn crop_column_widths_sum_to_the_original_with_height_unchanged(
        width in 2u32..500,
        height in 1u32..500,
    ) {
        let img = DynamicImage::new_rgb8(width, height);
        let left = crop_column(&img, true);
        let right = crop_column(&img, false);
        proptest::prop_assert_eq!(left.width() + right.width(), width);
        proptest::prop_assert_eq!(left.height(), height);
        proptest::prop_assert_eq!(right.height(), height);
        proptest::prop_assert!(left.width() >= 1);
        proptest::prop_assert!(right.width() >= 1);
    }

    #[test]
    fn cap_total_pixels_never_upscales_and_never_collapses_to_zero(
        width in 1u32..500,
        height in 1u32..500,
        max_pixels in 1u64..250_000,
    ) {
        let img = DynamicImage::new_rgb8(width, height);
        let capped = cap_total_pixels(img, max_pixels);
        proptest::prop_assert!(capped.width() >= 1);
        proptest::prop_assert!(capped.height() >= 1);
        let original = u64::from(width) * u64::from(height);
        if original <= max_pixels {
            proptest::prop_assert_eq!((capped.width(), capped.height()), (width, height));
        } else {
            proptest::prop_assert!(capped.width() <= width);
            proptest::prop_assert!(capped.height() <= height);
        }
    }
}
