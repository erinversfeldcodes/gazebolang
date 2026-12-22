// #[component] already enforces call sites use the returned view; clippy's
// pedantic must_use_candidate doesn't see through the macro expansion.
#![allow(clippy::must_use_candidate)]

use crate::account::{
    ChangePassword, ConfirmPasswordReset, CreateInvite, LogIn, RequestPasswordReset,
    SetDailyNewCardLimit, SignUpViaInvite, UpdateEmail, UpdateName, current_profile,
    current_user_name, user_stats,
};
use crate::cards::{
    AddCardLink, CARD_TYPES, CARDS_PAGE_SIZE, CARDS_PAGE_SIZE_OPTIONS, CardLink, DeleteCard,
    DirectionInput, GradeCard, GradeInput, ImageSearchResult, ImportCardImage, LINK_TYPES,
    RemoveCardLink, ReviewOrderInput, SearchCardImages, get_card, list_tags, review_queue,
    search_cards,
};
use crate::decks::{
    AddCardToDeck, CreateDeck, Deck, DeleteDeck, RemoveCardFromDeck, RenameDeck, list_decks,
};
use crate::dictionary::{WordDefinition, get_word_definition};
use crate::dictionary_page::{DictionaryEntryPage, DictionaryPage};
use crate::dictionary_ui::{ClickableWord, DictionaryDetailsEditor};
use crate::media_recorder::RecordButton;
use crate::trainer_back_chain::BackChainGamePage;
use crate::trainer_minimal_pairs::MinimalPairTrainerPage;
use crate::trainer_sound_spelling::SoundSpellingTrainerPage;
use crate::trainer_spelling::SpellingTestPage;
use crate::wiki::{AddPageToCard, PageTreeNode, RemovePageFromCard, list_page_tree};
use crate::wiki_ui::{WikiListPage, WikiPage, page_path_label};
use leptos::html;
use leptos::prelude::*;
// Deliberately not leptos_meta::{Stylesheet, Title, MetaTags,
// provide_meta_context} — see shell()'s doc comment for why.
use leptos_router::{
    StaticSegment,
    components::{A, Form, Redirect, Route, Router, Routes},
    hooks::{use_location, use_navigate, use_params_map, use_query_map},
    path,
};
use uuid::Uuid;

/// `card.youtube_url` is always already a normalized
/// `youtube.com/embed/{id}` URL by the time it reaches here (validated
/// and canonicalized server-side in main.rs, never the raw link a user
/// pasted), so this is just the embed markup — no parsing needed. Shared
/// across the card list, card detail, and review pages rather than
/// repeated, since it's the exact same three attributes everywhere.
pub(crate) fn youtube_embed(url: String) -> impl IntoView {
    view! { <iframe src=url width="560" height="315" allowfullscreen=true></iframe> }
}

/// Renders a `?error=` query param — left by main.rs's raw multipart POST
/// handlers (`cards_new`/`cards_bulk`/`cards_update`) on a failed
/// submission, see `error_redirect` there — with the same `"Error: "`
/// paragraph every `ActionForm`-based error in this file already uses. A
/// reactive read (every call site embeds this as `{move || form_error_banner()}`):
/// `leptos_router::Form`'s same-origin redirect handling navigates
/// client-side rather than hard-reloading, so a `?error=` that lands after
/// a `Form` submit is a query change on an already-mounted route, not a
/// fresh mount — a `get_untracked()` read here would never see it.
fn form_error_banner() -> impl IntoView {
    let query = use_query_map();
    query
        .get()
        .get("error")
        .map(|message| view! { <p>"Error: " {message}</p> })
}

/// A submit button for a destructive `ActionForm` that requires two clicks:
/// the first arms it (relabeling to "Confirm delete?" for a few seconds)
/// without submitting, the second lets the click proceed as a normal submit.
/// Avoids pulling in a modal/dialog for a single low-frequency action that's
/// already behind its own form; `armed` must be a signal local to this one
/// button (a fresh `RwSignal::new(false)` per call site, or per loop
/// iteration for a repeated button like one delete-per-row).
pub(crate) fn confirm_button(label: &'static str, armed: RwSignal<bool>) -> impl IntoView {
    view! {
        <button
            type="submit"
            class:armed=armed
            on:click=move |ev| {
                if !armed.get_untracked() {
                    ev.prevent_default();
                    armed.set(true);
                    set_timeout(move || armed.set(false), std::time::Duration::from_secs(4));
                }
            }
        >
            {move || if armed.get() { "Confirm delete?" } else { label }}
        </button>
    }
}

/// Search-and-pick an image for a card's `image_url`, as an alternative to
/// uploading a file directly. The English text here is deliberately never
/// part of the submitted card form — it only ever drives
/// `search_card_images`, never gets stored or shown on the card itself
/// (unlike target_text, which is the target-language word/phrase).
/// Picking a thumbnail re-fetches and re-hosts the full image server-side
/// (see `cards::import_card_image`) rather than linking the provider's own
/// URL, so a card's image is always something this app hosts, same as a
/// direct upload. The caller renders the resulting `chosen_image_url` as a
/// hidden form field — see `NewCardPage`/`EditCardPage`.
#[component]
fn ImageSearchPicker(
    chosen_image_url: RwSignal<Option<String>>,
    /// Pre-fills the search field — used by `BulkAddPage`, where the
    /// English word was already given as part of the pasted list, so the
    /// user shouldn't have to retype it per card just to search.
    #[prop(default = String::new())]
    initial_query: String,
) -> impl IntoView {
    let english_text = RwSignal::new(initial_query.clone());
    let search = ServerAction::<SearchCardImages>::new();
    let import = ServerAction::<ImportCardImage>::new();

    Effect::new(move |_| {
        if let Some(Ok(url)) = import.value().get() {
            chosen_image_url.set(Some(url));
        }
    });

    view! {
        <div class="image-search">
            <label>
                "English translation (used only to search for an image — never stored on the card)"
                <input
                    type="text"
                    value=initial_query
                    on:input=move |ev| english_text.set(event_target_value(&ev))
                />
            </label>
            <button
                type="button"
                on:click=move |_| {
                    search.dispatch(SearchCardImages { query: english_text.get_untracked() });
                }
            >
                "Search images"
            </button>
            {move || search.pending().get().then(|| view! { <p>"Searching…"</p> })}
            // Once an image is chosen, the stale results grid from whatever
            // search produced it has nothing left to do — confirmed live it
            // was staying mounted (search.value() only ever changes on a
            // new search, not on a pick) and sitting there underneath the
            // chosen-image preview. Hidden rather than cleared: "Remove"
            // below un-chooses without forcing a re-search, and the same
            // results reappear right where they were.
            {move || {
                (chosen_image_url.get().is_none())
                    .then(|| {
                        view! {
                            {move || {
                                // Distinguishes "haven't searched yet" (None, show
                                // nothing) from "searched and every provider came
                                // back empty" (an Ok with no results) — without
                                // this, a search that genuinely found nothing
                                // looks identical to never having searched at
                                // all, with no signal that redoing it with
                                // different text might help.
                                search
                                    .value()
                                    .get()
                                    .and_then(|result| match result {
                                        Ok(results) if results.is_empty() => {
                                            Some(
                                                view! {
                                                    <p>"No images found — try different search text."</p>
                                                }
                                                    .into_any(),
                                            )
                                        }
                                        Ok(_) => None,
                                        Err(e) => {
                                            Some(view! { <p>"Error: " {e.to_string()}</p> }.into_any())
                                        }
                                    })
                            }}
                            <div class="image-search-results">
                                {move || {
                                    let results: Vec<ImageSearchResult> = search
                                        .value()
                                        .get()
                                        .and_then(Result::ok)
                                        .unwrap_or_default();
                                    results
                                        .into_iter()
                                        .map(|r| {
                                            let provider = r.provider.clone();
                                            let id = r.id.clone();
                                            view! {
                                                <img
                                                    src=r.thumbnail_url
                                                    alt=r.description
                                                    class="image-search-thumb"
                                                    data-provider=r.provider.clone()
                                                    on:click=move |_| {
                                                        import
                                                            .dispatch(ImportCardImage {
                                                                provider: provider.clone(),
                                                                id: id.clone(),
                                                            });
                                                    }
                                                />
                                            }
                                        })
                                        .collect_view()
                                }}
                            </div>
                        }
                    })
            }}
            {move || import.pending().get().then(|| view! { <p>"Adding image…"</p> })}
            {move || {
                import.value().get().and_then(Result::err).map(|e| {
                    view! { <p>"Error: " {e.to_string()}</p> }
                })
            }}
            {move || {
                chosen_image_url.get().map(|url| view! {
                    <div class="image-search-chosen">
                        <img src=url alt="chosen image" />
                        <button type="button" on:click=move |_| chosen_image_url.set(None)>
                            "Remove"
                        </button>
                    </div>
                })
            }}
        </div>
    }
}

/// Which of `MediaAttachmentFields`' media fields a given card type
/// actually uses. Each type wants a specific, narrow subset: images for
/// `image_to_target`, audio for `sound_to_written`, both for
/// `image_to_audio`, and video (an uploaded file or a `YouTube` link) for
/// `video_to_written` only — no other type offers video or `YouTube`.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct MediaFields {
    image: bool,
    audio: bool,
    /// Video file *and* `YouTube` link — they're the same kind of prompt.
    video: bool,
}

impl MediaFields {
    /// Adds whatever a card already carries, so an existing attachment
    /// that its type wouldn't normally offer is still visible (and
    /// removable) on its edit form.
    fn with_existing(self, image: bool, audio: bool, video: bool) -> Self {
        Self {
            image: self.image || image,
            audio: self.audio || audio,
            video: self.video || video,
        }
    }
}

/// `card_type`'s nominal `MediaFields` — shared by `NewCardPage`/
/// `BulkAddPage` and `EditCardPage` (which widens it with
/// `MediaFields::with_existing`).
fn media_fields_for(card_type: &str) -> MediaFields {
    match card_type {
        "sound_to_written" => MediaFields {
            audio: true,
            ..MediaFields::default()
        },
        "video_to_written" => MediaFields {
            video: true,
            ..MediaFields::default()
        },
        "image_to_audio" => MediaFields {
            image: true,
            audio: true,
            ..MediaFields::default()
        },
        _ => MediaFields {
            image: true,
            ..MediaFields::default()
        },
    }
}

/// The image/audio/video/YouTube attachment fields shared by `NewCardPage`,
/// `EditCardPage`, and `BulkAddPage` — previously hand-duplicated between
/// the first two with only label wording and the presence of "remove"
/// checkboxes differing. `editing` switches between "Image file" (create)
/// and "Replace image (optional)" (edit) wording for all four fields; the
/// `has_*` flags gate each "Remove X" checkbox, since there's nothing to
/// remove on a brand new card (NewCardPage/BulkAddPage never pass `true`
/// for any of them).
#[component]
fn MediaAttachmentFields(
    chosen_image_url: RwSignal<Option<String>>,
    audio_input: NodeRef<html::Input>,
    video_input: NodeRef<html::Input>,
    #[prop(default = false)] editing: bool,
    #[prop(default = false)] has_image: bool,
    #[prop(default = false)] has_audio: bool,
    #[prop(default = false)] has_video: bool,
    #[prop(default = false)] has_youtube: bool,
    #[prop(default = MediaFields { image: true, audio: true, video: false })] fields: MediaFields,
    // Appended to every field name below ("image", "audio", "card_type",
    // ...) — empty for NewCardPage/EditCardPage (one card per form, so
    // plain names), `"_{idx}"` for BulkAddPage (many cards in one
    // multipart submission, needing distinguishable field names per draft
    // — see main.rs's parse_bulk_multipart).
    #[prop(default = String::new())] field_suffix: String,
    // Pre-fills ImageSearchPicker's own search field — see its
    // `initial_query` doc comment for why (BulkAddPage already knows the
    // English word from the pasted list; NewCardPage/EditCardPage have
    // nothing to prefill it with).
    #[prop(default = String::new())] search_query: String,
) -> impl IntoView {
    let image_label = if editing {
        "Replace image (optional)"
    } else {
        "Image file"
    };
    let audio_label = if editing {
        "Replace audio (optional)"
    } else {
        "Audio file"
    };
    let video_label = if editing {
        "Replace video (optional)"
    } else {
        "Video file"
    };
    let youtube_label = if editing {
        "Replace YouTube link (optional)"
    } else {
        "Or link a YouTube video"
    };

    let audio_fields = view! {
        <label>
            {audio_label}
            <input
                type="file"
                name=format!("audio{field_suffix}")
                accept="audio/*"
                node_ref=audio_input
            />
        </label>
        <RecordButton kind="audio" target_input=audio_input />
        {has_audio.then(|| view! {
            <label>
                <input type="checkbox" name=format!("remove_audio{field_suffix}") />
                "Remove audio"
            </label>
        })}
    };

    let image_fields = view! {
        <label>
            {image_label}
            <input type="file" name=format!("image{field_suffix}") accept="image/*" />
        </label>
        <ImageSearchPicker chosen_image_url=chosen_image_url initial_query=search_query />
        {
            let field_suffix = field_suffix.clone();
            move || {
                let field_suffix = field_suffix.clone();
                chosen_image_url.get().map(|url| view! {
                    <input type="hidden" name=format!("image_url{field_suffix}") value=url />
                })
            }
        }
        {has_image.then(|| view! {
            <label>
                <input type="checkbox" name=format!("remove_image{field_suffix}") />
                "Remove image"
            </label>
        })}
    };

    let show_video = fields.video;
    let show_youtube = fields.video;

    view! {
        {fields.image.then_some(image_fields)}
        {fields.audio.then_some(audio_fields)}
        {show_video.then(|| view! {
            <label>
                {video_label}
                <input
                    type="file"
                    name=format!("video{field_suffix}")
                    accept="video/*"
                    node_ref=video_input
                />
            </label>
            <RecordButton kind="video" target_input=video_input />
            {has_video.then(|| view! {
                <label>
                    <input type="checkbox" name=format!("remove_video{field_suffix}") />
                    "Remove video"
                </label>
            })}
        })}
        {show_youtube.then(|| view! {
            <label>
                {youtube_label}
                <input
                    type="url"
                    name=format!("youtube_url{field_suffix}")
                    placeholder="https://www.youtube.com/watch?v=..."
                />
            </label>
            {has_youtube.then(|| view! {
                <label>
                    <input type="checkbox" name=format!("remove_youtube{field_suffix}") />
                    "Remove YouTube link"
                </label>
            })}
        })}
    }
    .into_any()
}

// `<Stylesheet>`/`<Title>`/`<MetaTags/>` (leptos_meta) are deliberately not
// used here, even though both tags are static and sit at an unconditional,
// top-level position in App()'s view — confirmed live (gazebo.fly.dev
// panicking on every /cards/:id hydration, "the framework expected a marker
// node, but found this instead: nav") that leptos_meta 0.8.7 (on leptos
// 0.8.22/tachys 0.2.19, the latest mutually-released 0.8.x line as of this
// fix) doesn't leave a matching hydration marker in <body> for tags whose
// actual rendered output is teleported into <head> — the client-side
// hydration walker then consumes the Router's own first node (<nav>) trying
// to satisfy that phantom expectation, and the whole page's event listeners
// never finish attaching. WikiEditor already hit the same class of bug for
// its own injected <script>/<link> and worked around it by never going
// through leptos_meta at all (see its own doc comment) — this is that same
// fix applied to the two tags App() itself declared. Both are static (never
// change per route), so hardcoding them directly into this non-hydrated
// shell is strictly equivalent and sidesteps the mechanism entirely.
pub fn shell(options: LeptosOptions) -> impl IntoView {
    view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8"/>
                <meta name="viewport" content="width=device-width, initial-scale=1"/>
                // Real-user performance beacon — see rum.js and perf.rs. First
                // in <head> so it's already listening when a later script
                // (the wasm bundle) errors or panics.
                <script inner_html=include_str!("rum.js")></script>
                <AutoReload options=options.clone() />
                <HydrationScripts options/>
                <link id="leptos" rel="stylesheet" href="/pkg/web.css"/>
                <title>"Gazebo"</title>
            </head>
            <body>
                <App/>
            </body>
        </html>
    }
}

#[component]
pub fn App() -> impl IntoView {
    let auth = Resource::new(|| (), |()| current_user_name());

    view! {
        <Router>
            <nav>
                // Grouped by purpose rather than 9 flat links: content you
                // browse stays flat and always visible (including signed
                // out, since all three are public-read); creating a card
                // and account/admin actions each collapse into their own
                // <details> menu, the same disclosure pattern used
                // everywhere else in this app (Reveal, dictionary details)
                // rather than a new interaction model. Also makes room for
                // Grammar without the nav growing past this.
                <Transition fallback=|| view! { <A href="/" exact=true>"Cards"</A> }>
                    {move || {
                        // Read reactively *before* the Suspend's async block
                        // — a signal read after an .await point inside
                        // Suspend doesn't reliably retrigger this closure,
                        // so the current-page highlight would go stale.
                        let path = use_location().pathname.get();
                        let in_cards_section =
                            path == "/" || path == "/new" || path == "/bulk-add"
                                || path.starts_with("/cards/");
                        Suspend::new(async move {
                            // Signed out: a plain link, same as Decks/Grammar
                            // — there's nothing to add without an account.
                            // Signed in: folded into one dropdown rather
                            // than a separate top-level "Add" — card
                            // creation is the only thing it ever did
                            // (Decks/Grammar already have their own inline
                            // "create" UI), so a second nav item for it was
                            // redundant. The trigger is a real <A>, opened on
                            // hover (CSS :hover/:focus-within on .nav-menu in
                            // main.css) rather than click, so clicking it
                            // navigates straight to "/" instead of toggling
                            // a menu — which is also why "All cards" isn't
                            // repeated as a dropdown item below. <A exact>
                            // only covers the exact "/" match, so the broader
                            // in-section highlight still needs its own class.
                            match auth.await.ok().flatten() {
                                Some(_) => view! {
                                    <div class="nav-menu">
                                        <A href="/" exact=true {..} class:nav-menu-current=in_cards_section>
                                            "Cards"
                                        </A>
                                        <div class="nav-menu-items">
                                            <A href="/new">"Add a card"</A>
                                            <A href="/bulk-add">"Bulk add"</A>
                                        </div>
                                    </div>
                                }.into_any(),
                                None => view! { <A href="/" exact=true>"Cards"</A> }.into_any(),
                            }
                        })
                    }}
                </Transition>
                " · "
                <A href="/decks">"Decks"</A>
                " · "
                <A href="/wiki">"Grammar"</A>
                " · "
                <A href="/dictionary">"Dictionary"</A>
                // Public like Decks/Grammar — nothing is mutated or
                // persisted by walking a back-chain, so it needs no
                // account, unlike the other two practice modes below.
                " · "
                <A href="/train/back-chain">"Back-chain"</A>
                <Transition fallback=|| ()>
                    {move || {
                        Suspend::new(async move {
                        match auth.await.ok().flatten() {
                            Some(_) => view! {
                                " · "
                                // Review and the other drills used to be two
                                // separate top-level items ("Review" plus a
                                // "Practice" dropdown); folded into one since
                                // they're all study activities and a user
                                // reaching for one is usually open to the
                                // others. Opens on hover (see .nav-menu in
                                // main.css), same as the Cards/Account
                                // menus — minimal pairs and the spelling test
                                // both need an account (their attempts are
                                // per-user), so this dropdown lives in the
                                // signed-in-only branch, unlike Back-chain
                                // above, which stays a separate, public,
                                // standalone link rather than joining this
                                // menu, since folding it in here would hide
                                // it from signed-out visitors.
                                <div class="nav-menu">
                                    <A href="/review" exact=true>"Review"</A>
                                    <div class="nav-menu-items">
                                        <A href="/train/minimal-pairs">"Minimal pairs"</A>
                                        <A href="/train/spelling">"Spelling test"</A>
                                        <A href="/train/sound-spelling">"Sound-spelling"</A>
                                    </div>
                                </div>
                                " · "
                                // Opens on hover (see .nav-menu in main.css),
                                // same as the Cards menu above — clicking
                                // "Account" navigates straight to /account,
                                // so it isn't repeated as a dropdown item.
                                <div class="nav-menu">
                                    <A href="/account" exact=true>"Account"</A>
                                    <div class="nav-menu-items">
                                        <A href="/stats">"Stats"</A>
                                        <A href="/settings">"Settings"</A>
                                        <a href="/auth/logout">"Sign out"</a>
                                    </div>
                                </div>
                            }.into_any(),
                            None => view! {
                                " · "<A href="/login">"Sign in"</A>
                                " · "<A href="/signup">"Sign up"</A>
                            }.into_any(),
                        }
                        })
                    }}
                </Transition>
            </nav>
            <main>
                // Three deliberately different auth-gating shapes below,
                // not an accident of implementation order:
                //  1. No meaningful signed-out use (NewCardPage,
                //     BulkAddPage, ReviewPage, StatsPage, SettingsPage,
                //     AccountPage) hard-redirects to /login via a
                //     `<Redirect>` inside its own Suspend block.
                //  2. A genuine public read-only view (EditCardPage,
                //     DecksPage, WikiListPage, WikiPage — browsing
                //     cards/decks/wiki pages is intentionally open to
                //     anyone, per the shared-pool model) instead degrades
                //     gracefully: it renders for everyone, and conditions
                //     only the mutating bits on `signed_in.then(...)`.
                //  3. CardListPage checks nothing at all — its
                //     `<details>`/"Reveal" is a content-reveal idiom
                //     (hide the answer, not the page), unrelated to
                //     sign-in state.
                <Routes fallback=|| view! { <p>"Page not found."</p> }>
                    <Route path=StaticSegment("") view=CardListPage/>
                    <Route path=StaticSegment("new") view=NewCardPage/>
                    <Route path=StaticSegment("bulk-add") view=BulkAddPage/>
                    <Route path=path!("/cards/:id") view=EditCardPage/>
                    <Route path=StaticSegment("decks") view=DecksPage/>
                    <Route path=StaticSegment("dictionary") view=DictionaryPage/>
                    <Route path=path!("/dictionary/:id") view=DictionaryEntryPage/>
                    <Route path=StaticSegment("wiki") view=WikiListPage/>
                    // The slug is cosmetic — routing is by :id alone, so a
                    // page surviving a rename/reparent never breaks a link
                    // to it, the same reason /cards/:id doesn't carry a
                    // slug either. *path is unused (not even read via
                    // use_params_map) on purpose: it only exists so the
                    // wildcard segment is present for links built as
                    // /wiki/{id}/{slug} to resolve at all.
                    <Route path=path!("/wiki/:id/*path") view=WikiPage/>
                    <Route path=StaticSegment("review") view=ReviewPage/>
                    // path!, not StaticSegment: StaticSegment matches
                    // exactly one path segment and 404s on any `/` inside
                    // its literal that the real URL hasn't already
                    // consumed — confirmed live — so a single StaticSegment
                    // can never match a multi-segment literal like
                    // "train/minimal-pairs". Same reason /cards/:id and
                    // /wiki/:id/*path above use path! instead.
                    <Route path=path!("/train/minimal-pairs") view=MinimalPairTrainerPage/>
                    <Route path=path!("/train/back-chain") view=BackChainGamePage/>
                    <Route path=path!("/train/spelling") view=SpellingTestPage/>
                    <Route path=path!("/train/sound-spelling") view=SoundSpellingTrainerPage/>
                    <Route path=StaticSegment("stats") view=StatsPage/>
                    <Route path=StaticSegment("settings") view=SettingsPage/>
                    <Route path=StaticSegment("account") view=AccountPage/>
                    <Route path=StaticSegment("login") view=LoginPage/>
                    <Route path=StaticSegment("signup") view=SignupPage/>
                    <Route path=StaticSegment("forgot-password") view=ForgotPasswordPage/>
                    <Route path=StaticSegment("reset-password") view=ResetPasswordPage/>
                </Routes>
            </main>
        </Router>
    }
}

/// Signup/login both end by setting a session cookie server-side and then
/// need the browser to actually pick it up. A client-side route change
/// (`use_navigate`, as `EditCardPage` uses after a delete) wouldn't do
/// that: `App`'s top-level nav `Resource` was already fetched once at
/// mount and a SPA-style transition never re-runs it. A full top-level
/// navigation does, so this deliberately uses a real browser navigation
/// rather than the router.
fn reload_to(path: &str) {
    _ = window().location().set_href(path);
}

#[component]
fn LoginPage() -> impl IntoView {
    let log_in = ServerAction::<LogIn>::new();
    let query = use_query_map();
    let just_reset = move || query.read().get("reset").as_deref() == Some("success");

    Effect::new(move |_| {
        if matches!(log_in.value().get(), Some(Ok(()))) {
            reload_to("/");
        }
    });

    view! {
        <h1>"Sign in"</h1>
        {move || just_reset().then(|| view! {
            <p>"Password updated — sign in with your new password."</p>
        })}
        <ActionForm action=log_in>
            <label>"Email" <input type="email" name="email" /></label>
            <label>"Password" <input type="password" name="password" /></label>
            <button type="submit">"Sign in"</button>
        </ActionForm>
        {move || {
            log_in.value().get().and_then(Result::err).map(|e| {
                view! { <p>"Error: " {e.to_string()}</p> }
            })
        }}
        <p><A href="/forgot-password">"Forgot your password?"</A></p>
    }
}

/// Reachable only via an invite link (`?token=...`) — open self-serve
/// signup doesn't exist any more, see `account::sign_up_via_invite`'s doc
/// comment. Same `use_query_map()`-seeded-token shape as
/// `ResetPasswordPage`.
#[component]
fn SignupPage() -> impl IntoView {
    let sign_up = ServerAction::<SignUpViaInvite>::new();
    let query = use_query_map();
    let token = move || query.read().get("token").unwrap_or_default();

    Effect::new(move |_| {
        if matches!(sign_up.value().get(), Some(Ok(()))) {
            reload_to("/");
        }
    });

    view! {
        <h1>"Sign up"</h1>
        {move || {
            token().is_empty().then(|| view! {
                <p>"This signup link is invalid — ask whoever invited you for a fresh one."</p>
            })
        }}
        <ActionForm action=sign_up>
            <input type="hidden" name="token" value=token() />
            <label>"Name" <input type="text" name="name" /></label>
            <label>"Password" <input type="password" name="password" /></label>
            <label>"Confirm password" <input type="password" name="confirm_password" /></label>
            <button type="submit">"Sign up"</button>
        </ActionForm>
        {move || {
            sign_up.value().get().and_then(Result::err).map(|e| {
                view! { <p>"Error: " {e.to_string()}</p> }
            })
        }}
        <p><A href="/login">"Already have an account? Sign in"</A></p>
    }
}

#[component]
fn ForgotPasswordPage() -> impl IntoView {
    let request_reset = ServerAction::<RequestPasswordReset>::new();

    view! {
        <h1>"Forgot your password?"</h1>
        <ActionForm action=request_reset>
            <label>"Email" <input type="email" name="email" /></label>
            <button type="submit">"Send reset link"</button>
        </ActionForm>
        {move || {
            request_reset
                .value()
                .get()
                .map(|result| match result {
                    Ok(()) => view! {
                        <p>"If an account with that email exists, we've sent a password reset link."</p>
                    }.into_any(),
                    Err(e) => view! { <p>"Error: " {e.to_string()}</p> }.into_any(),
                })
        }}
    }
}

#[component]
fn ResetPasswordPage() -> impl IntoView {
    let confirm_reset = ServerAction::<ConfirmPasswordReset>::new();
    let query = use_query_map();
    let token = move || query.read().get("token").unwrap_or_default();

    Effect::new(move |_| {
        if matches!(confirm_reset.value().get(), Some(Ok(()))) {
            reload_to("/login?reset=success");
        }
    });

    view! {
        <h1>"Reset your password"</h1>
        {move || {
            token().is_empty().then(|| view! { <p>"This password reset link is invalid."</p> })
        }}
        <ActionForm action=confirm_reset>
            <input type="hidden" name="token" value=token() />
            <label>"New password" <input type="password" name="password" /></label>
            <label>"Confirm new password" <input type="password" name="confirm_password" /></label>
            <button type="submit">"Reset password"</button>
        </ActionForm>
        {move || {
            confirm_reset.value().get().and_then(Result::err).map(|e| {
                view! { <p>"Error: " {e.to_string()}</p> }
            })
        }}
    }
}

#[component]
fn CardListPage() -> impl IntoView {
    // Seeded from `?deck=<id>` so DecksPage's "go see this deck's cards"
    // links actually land pre-filtered, not just on an unfiltered list.
    let query = use_query_map();
    let tag_filter = RwSignal::new(None::<String>);
    let deck_filter = RwSignal::new(
        query
            .get_untracked()
            .get("deck")
            .and_then(|id| Uuid::parse_str(&id).ok()),
    );
    let page = RwSignal::new(0_i64);
    let page_size = RwSignal::new(CARDS_PAGE_SIZE);

    let tags = Resource::new(|| (), |()| list_tags());
    let decks = Resource::new(|| (), |()| list_decks());
    let delete = ServerAction::<DeleteCard>::new();
    let cards = Resource::new(
        move || {
            (
                tag_filter.get(),
                deck_filter.get(),
                page.get(),
                page_size.get(),
                delete.version().get(),
            )
        },
        |(tag, deck_id, page, page_size, _)| {
            crate::cards::list_cards(tag, deck_id, page, page_size)
        },
    );

    // A delete can empty out the last page (e.g. the one card left on page
    // 3 just got deleted) — step back a page rather than show a "no cards"
    // message the user could only escape by editing the URL or re-opening
    // a filter dropdown.
    Effect::new(move |_| {
        if let Some(Ok(result)) = cards.get()
            && result.cards.is_empty()
            && page.get_untracked() > 0
        {
            page.update(|p| *p -= 1);
        }
    });

    view! {
        <h1>"Cards"</h1>
        <div class="card-filters">
            // Previously only reachable via the nav bar's "Cards ▾" dropdown
            // — confirmed live that was the only way in, one extra hop from
            // the page you're already looking at the cards on.
            <A href="/new" attr:class="card-filters-add">"Add a card"</A>
            <label>
                "Filter by tag "
                <select
                    prop:value=move || tag_filter.get().unwrap_or_default()
                    on:change=move |ev| {
                        let value = event_target_value(&ev);
                        tag_filter.set(if value.is_empty() { None } else { Some(value) });
                        page.set(0);
                    }
                >
                    <option value="">"All tags"</option>
                    <Transition fallback=|| ()>
                        {move || Suspend::new(async move {
                            tags.await.unwrap_or_default().into_iter().map(|tag| {
                                view! { <option value=tag.clone()>{tag.clone()}</option> }
                            }).collect_view()
                        })}
                    </Transition>
                </select>
            </label>
            " "
            <label>
                "Filter by deck "
                <select
                    prop:value=move || deck_filter.get().map_or_default(|id| id.to_string())
                    on:change=move |ev| {
                        let value = event_target_value(&ev);
                        deck_filter.set(Uuid::parse_str(&value).ok());
                        page.set(0);
                    }
                >
                    <option value="">"All decks"</option>
                    <Transition fallback=|| ()>
                        {move || Suspend::new(async move {
                            decks.await.unwrap_or_default().into_iter().map(|deck| {
                                view! { <option value=deck.id.to_string()>{deck.name}</option> }
                            }).collect_view()
                        })}
                    </Transition>
                </select>
            </label>
            " "
            <label>
                "Cards per page "
                <select
                    prop:value=move || page_size.get().to_string()
                    on:change=move |ev| {
                        if let Ok(new_size) = event_target_value(&ev).parse::<i64>() {
                            // Keep the first card currently on screen in
                            // view rather than snapping back to page 1.
                            let first_item = page.get_untracked() * page_size.get_untracked();
                            page_size.set(new_size);
                            page.set(first_item / new_size);
                        }
                    }
                >
                    {CARDS_PAGE_SIZE_OPTIONS.into_iter().map(|n| view! {
                        <option value=n.to_string()>{n.to_string()}</option>
                    }).collect_view()}
                </select>
            </label>
        </div>
        <Transition fallback=|| view! { <p>"Loading…"</p> }>
            {move || Suspend::new(async move {
                match cards.await {
                    Ok(result) if result.cards.is_empty() => {
                        // Distinguish "nothing matches this filter" from
                        // "you have zero cards at all" — only the latter
                        // gets a call to action, since a narrow filter was
                        // the user's own deliberate choice.
                        let unfiltered = tag_filter.get_untracked().is_none()
                            && deck_filter.get_untracked().is_none();
                        if unfiltered {
                            view! {
                                <p>"No cards yet. " <A href="/new">"Add the first one"</A>"."</p>
                            }
                            .into_any()
                        } else {
                            view! { <p>"No cards match these filters."</p> }.into_any()
                        }
                    }
                    Ok(result) => {
                        let total = result.total;
                        let current_page = page.get_untracked();
                        let size = page_size.get_untracked();
                        let total_pages = ((total + size - 1) / size).max(1);
                        view! {
                        <CardPager page current_page total_pages total size />
                        <ul class="card-grid">
                            {result.cards
                                .into_iter()
                                .map(|card| {
                                    let edit_href = format!("/cards/{}", card.id);
                                    // The small preview when there is one: the grid shows
                                    // up to 200 of these, so full-size originals (often
                                    // 200-800 KB each) would dominate load time. Lazy, so
                                    // only the ones scrolled into view are fetched.
                                    let image = card.thumb_url.or(card.image_url);
                                    view! {
                                        <li>
                                            {card.source_text.map(|text| view! { <p>{text}</p> })}
                                            {image.map(|url| view! {
                                                <img src=url alt="" loading="lazy" decoding="async" />
                                            })}
                                            {card
                                                .audio_url
                                                .map(|url| view! { <audio controls src=url></audio> })}
                                            {card
                                                .video_url
                                                .map(|url| view! { <video controls src=url></video> })}
                                            {card.youtube_url.map(youtube_embed)}
                                            // The grid is a browsing/self-test view — only the
                                            // prompt (media, if any — or source_text for a
                                            // sentence_translation card) shows up front, same
                                            // as ReviewPage and EditCardPage's signed-out view.
                                            // target_text is the answer, behind Reveal.
                                            <details>
                                                <summary>"Reveal"</summary>
                                                <span>{card.target_text}</span>
                                            </details>
                                            <div class="card-grid-actions">
                                                <A href=edit_href>"Edit"</A>
                                                // Deliberately a single click,
                                                // no arm-then-confirm step —
                                                // asked for directly, and
                                                // matches this app's existing
                                                // "acceptable for 4 trusted
                                                // users" tolerance for low
                                                // ceremony elsewhere (e.g.
                                                // EditCardPage's own delete
                                                // also dispatches immediately
                                                // once armed; this just drops
                                                // the arm step for the
                                                // one-tap case this grid view
                                                // is for).
                                                <button
                                                    type="button"
                                                    on:click=move |_| {
                                                        delete.dispatch(DeleteCard { card_id: card.id });
                                                    }
                                                >
                                                    "Delete"
                                                </button>
                                            </div>
                                        </li>
                                    }
                                })
                                .collect_view()}
                        </ul>
                        <CardPager page current_page total_pages total size />
                    }
                    .into_any()
                    }
                    Err(e) => view! { <p>"Error loading cards: " {e.to_string()}</p> }.into_any(),
                }
            })}
        </Transition>
    }
}

/// "Showing 51–100 of 3,336", first/previous/next/last buttons and a page
/// box to jump straight to a page. Rendered above and below the grid so
/// it's reachable without scrolling past a screenful of images.
#[component]
pub(crate) fn CardPager(
    page: RwSignal<i64>,
    current_page: i64,
    total_pages: i64,
    total: i64,
    size: i64,
) -> impl IntoView {
    let first = current_page * size + 1;
    let last = ((current_page + 1) * size).min(total);
    let at_start = current_page == 0;
    let at_end = current_page + 1 >= total_pages;
    view! {
        <div class="card-pager">
            <span class="card-pager-range">
                {format!("Showing {first}–{last} of {total}")}
            </span>
            <button type="button" disabled=at_start on:click=move |_| page.set(0)>
                "First"
            </button>
            <button type="button" disabled=at_start on:click=move |_| page.update(|p| *p -= 1)>
                "Previous"
            </button>
            <label class="card-pager-jump">
                "Page "
                <input
                    type="number"
                    min="1"
                    max=total_pages.to_string()
                    prop:value=(current_page + 1).to_string()
                    on:change=move |ev| {
                        if let Ok(n) = event_target_value(&ev).parse::<i64>() {
                            page.set((n - 1).clamp(0, total_pages - 1));
                        }
                    }
                />
                {format!(" of {total_pages}")}
            </label>
            <button type="button" disabled=at_end on:click=move |_| page.update(|p| *p += 1)>
                "Next"
            </button>
            <button
                type="button"
                disabled=at_end
                on:click=move |_| page.set(total_pages - 1)
            >
                "Last"
            </button>
        </div>
    }
}

#[component]
fn NewCardPage() -> impl IntoView {
    let auth = Resource::new(|| (), |()| current_user_name());
    // Created alongside `auth`, before the Suspend below, so it fetches in
    // parallel rather than serialized behind auth resolving first — same
    // discipline `EditCardPage` uses for its own `decks`/`pages` resources.
    let decks = Resource::new(|| (), |()| list_decks());
    let audio_input: NodeRef<html::Input> = NodeRef::new();
    let video_input: NodeRef<html::Input> = NodeRef::new();
    let chosen_image_url: RwSignal<Option<String>> = RwSignal::new(None);
    let target_text_signal: RwSignal<String> = RwSignal::new(String::new());
    let card_type = RwSignal::new("image_to_target".to_string());
    // Confirmed live: the "Dictionary details" section always started
    // blank, even typing a word that already has a saved entry — e.g. a
    // second card for an already-documented word (an audio-prompt card
    // for "umfundi" after an image-prompt one already exists), where the
    // definition should just already be there, not need retyping. Looked
    // up once, on leaving the target_text field, rather than on every
    // keystroke (unlike wiki_sidebar's search, a remount here would wipe
    // out whatever the user had already started typing into the
    // dictionary fields themselves) — word_looked_up gates it to that one
    // shot, and word_lookup only ever moves None -> Some, so the
    // CardDictionarySection below only remounts if a match is actually
    // found.
    let word_lookup: RwSignal<Option<WordDefinition>> = RwSignal::new(None);
    let word_looked_up = RwSignal::new(false);

    view! {
        <h1>"Add a card"</h1>
        {move || form_error_banner()}
        <Transition fallback=|| view! { <p>"Loading…"</p> }>
            {move || Suspend::new(async move {
                if auth.await.ok().flatten().is_none() {
                    return view! { <Redirect path="/login"/> }.into_any();
                }
                view! {
                    <Form method="post" action="/cards/new" enctype="multipart/form-data".to_string()>
                        <label>
                            {move || if card_type.get() == "sentence_translation" {
                                "Target-language sentence"
                            } else {
                                "Target-language word/phrase"
                            }}
                            <input
                                type="text"
                                name="target_text"
                                on:input=move |ev| target_text_signal.set(event_target_value(&ev))
                                on:blur=move |_| {
                                    if word_looked_up.get_untracked() {
                                        return;
                                    }
                                    let text = target_text_signal.get_untracked();
                                    if text.trim().is_empty() {
                                        return;
                                    }
                                    word_looked_up.set(true);
                                    #[cfg(feature = "hydrate")]
                                    wasm_bindgen_futures::spawn_local(async move {
                                        if let Ok(Some(def)) = get_word_definition(text).await {
                                            word_lookup.set(Some(def));
                                        }
                                    });
                                }
                            />
                        </label>
                        <label>"Tags (comma separated)" <input type="text" name="tags" /></label>
                        <label>
                            "Card type "
                            <select
                                name="card_type"
                                on:change=move |ev| card_type.set(event_target_value(&ev))
                            >
                                {CARD_TYPES.iter().map(|(value, label)| {
                                    view! { <option value=*value selected=move || card_type.get() == *value>{*label}</option> }
                                }).collect_view()}
                            </select>
                        </label>
                        {move || {
                            if card_type.get() == "sentence_translation" {
                                view! {
                                    <label>
                                        "Known-language sentence"
                                        <input type="text" name="source_text" />
                                    </label>
                                }
                                .into_any()
                            } else {
                                view! {
                                    <MediaAttachmentFields
                                        chosen_image_url=chosen_image_url
                                        audio_input=audio_input
                                        video_input=video_input
                                        fields=media_fields_for(&card_type.get())
                                    />
                                }
                                .into_any()
                            }
                        }}
                        <label>
                            <input type="checkbox" name="two_way" />
                            "Two-way: also review back → front, scheduled independently"
                        </label>
                        {move || view! {
                            <CardDictionarySection
                                target_text_signal=target_text_signal
                                existing_definition=word_lookup.get()
                                embedded=true
                            />
                        }}
                        // Unchecked by default — there's no existing
                        // membership to reflect for a card that doesn't
                        // exist yet. Chosen deck ids ride this same
                        // multipart POST (see the "deck_id" arm in
                        // main.rs's parse_card_multipart) rather than a
                        // separate step, since there's no card id to
                        // dispatch a deck-toggle action against until the
                        // handler creates one.
                        <div class="card-section">
                            <p class="card-section-heading">"Decks"</p>
                            <Transition fallback=|| view! { <p>"Loading decks…"</p> }>
                                {move || Suspend::new(async move {
                                    match decks.await {
                                        Ok(decks) => decks
                                            .into_iter()
                                            .map(|deck| {
                                                view! {
                                                    <label>
                                                        <input
                                                            type="checkbox"
                                                            name="deck_id"
                                                            value=deck.id.to_string()
                                                        />
                                                        {deck.name}
                                                    </label>
                                                }
                                            })
                                            .collect_view()
                                            .into_any(),
                                        Err(e) => view! { <p>"Error: " {e.to_string()}</p> }.into_any(),
                                    }
                                })}
                            </Transition>
                        </div>
                        <button type="submit">"Add"</button>
                    </Form>
                    // No card_id exists until this form is submitted, so
                    // there's nothing a link control could attach to yet —
                    // this previews the three LINK_TYPES as inert pills
                    // rather than a control with nothing to do. The real
                    // "Related cards" UI lives on EditCardPage, once a
                    // card_id exists (see CardLinksSection).
                    <div class="card-section xref-teaser">
                        <p class="card-section-heading">"Cross-references"</p>
                        <p>
                            "Minimal pairs, sound-spelling correspondences, and back-chain steps are linked once this card has been saved and filed — from its own page."
                        </p>
                        <div class="xref-ghost-row">
                            {LINK_TYPES.iter().map(|(_, label, _)| {
                                view! { <span class="xref-ghost">{*label}</span> }
                            }).collect_view()}
                        </div>
                    </div>
                }
                .into_any()
            })}
        </Transition>
    }
}

/// One parsed line from the pasted list, waiting on the page for an image
/// before the batch is submitted. `key` is stable across this page's
/// lifetime (assigned once at parse time, never reused) so each draft's
/// own `ImageSearchPicker` keeps its chosen image if anything elsewhere on
/// the page re-renders.
#[derive(Debug, Clone)]
struct BulkDraft {
    key: usize,
    english: String,
    target_text: String,
}

/// Parses one `english,target word` line. The first comma splits english
/// from the target phrase; anything after a *second* comma stays part of
/// the target phrase rather than being treated as a parse error, so a
/// target phrase that itself contains a comma still works. `None` means
/// the line didn't look like "english,target" at all (missing comma, or
/// either side empty after trimming).
fn parse_bulk_line(line: &str) -> Option<(String, String)> {
    let (english, target) = line.trim().split_once(',')?;
    let english = english.trim();
    let target = target.trim();
    (!english.is_empty() && !target.is_empty()).then(|| (english.to_string(), target.to_string()))
}

#[component]
fn BulkAddPage() -> impl IntoView {
    let auth = Resource::new(|| (), |()| current_user_name());
    let raw_input = RwSignal::new(String::new());
    let drafts: RwSignal<Vec<BulkDraft>> = RwSignal::new(Vec::new());
    let skipped_lines: RwSignal<Vec<String>> = RwSignal::new(Vec::new());
    let next_key = RwSignal::new(0usize);

    // Parsing replaces `drafts` wholesale, which would also wipe out any
    // images already chosen on a re-parse — deliberately only ever
    // triggered by this explicit click, never reactively on every
    // keystroke, so starting to pick images is a safe point to stop
    // touching the textarea.
    let parse = move |_| {
        let mut parsed = Vec::new();
        let mut skipped = Vec::new();
        for line in raw_input.get_untracked().lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            match parse_bulk_line(line) {
                Some((english, target_text)) => {
                    let key = next_key.get_untracked();
                    next_key.set(key + 1);
                    parsed.push(BulkDraft {
                        key,
                        english,
                        target_text,
                    });
                }
                None => skipped.push(line.to_string()),
            }
        }
        drafts.set(parsed);
        skipped_lines.set(skipped);
    };

    view! {
        <h1>"Bulk add cards"</h1>
        <p class="page-intro">
            "Faster than adding one at a time — paste a whole list, check the parsed results, then create them together."
        </p>
        {move || form_error_banner()}
        <Transition fallback=|| view! { <p>"Loading…"</p> }>
            {move || Suspend::new(async move {
                if auth.await.ok().flatten().is_none() {
                    return view! { <Redirect path="/login"/> }.into_any();
                }
                view! {
                    <label>
                        "Paste one card per line: english,target word"
                        <textarea
                            rows="8"
                            on:input=move |ev| raw_input.set(event_target_value(&ev))
                        ></textarea>
                    </label>
                    <button type="button" on:click=parse>"Parse"</button>
                    {move || {
                        let skipped = skipped_lines.get();
                        (!skipped.is_empty()).then(|| {
                            let count = skipped.len();
                            let lines = skipped.join("; ");
                            view! {
                                <p>
                                    "Skipped " {count}
                                    " line(s) that weren't \"english,word\": " {lines}
                                </p>
                            }
                        })
                    }}
                    <Form method="post" action="/cards/bulk" enctype="multipart/form-data".to_string()>
                        {move || {
                            drafts
                                .get()
                                .into_iter()
                                .map(|draft| {
                                    let chosen_image_url: RwSignal<Option<String>> = RwSignal::new(None);
                                    let audio_input: NodeRef<html::Input> = NodeRef::new();
                                    let video_input: NodeRef<html::Input> = NodeRef::new();
                                    let card_type = RwSignal::new("image_to_target".to_string());
                                    let idx = draft.key;
                                    let suffix = format!("_{idx}");
                                    view! {
                                        // .card-section gives each draft the same
                                        // bordered-box treatment NewCardPage's
                                        // "Decks" block already uses — confirmed
                                        // live that without it, a page of several
                                        // drafts ran together into one
                                        // undifferentiated wall of fields with no
                                        // visual boundary between "this card" and
                                        // "the next one".
                                        <div class="card-section bulk-draft">
                                            <p class="card-section-heading">
                                                {draft.target_text.clone()} " (" {draft.english.clone()} ")"
                                            </p>
                                            <input
                                                type="hidden"
                                                name=format!("target_text{suffix}")
                                                value=draft.target_text.clone()
                                            />
                                            <label>
                                                "Card type "
                                                <select
                                                    name=format!("card_type{suffix}")
                                                    on:change=move |ev| card_type.set(event_target_value(&ev))
                                                >
                                                    {CARD_TYPES.iter().map(|(value, label)| {
                                                        view! { <option value=*value selected=move || card_type.get() == *value>{*label}</option> }
                                                    }).collect_view()}
                                                </select>
                                            </label>
                                            {move || {
                                                if card_type.get() == "sentence_translation" {
                                                    view! {
                                                        <label>
                                                            "Known-language sentence"
                                                            <input
                                                                type="text"
                                                                name=format!("source_text{suffix}")
                                                            />
                                                        </label>
                                                    }
                                                        .into_any()
                                                } else {
                                                    view! {
                                                        <MediaAttachmentFields
                                                            chosen_image_url=chosen_image_url
                                                            audio_input=audio_input
                                                            video_input=video_input
                                                            fields=media_fields_for(&card_type.get())
                                                            field_suffix=suffix.clone()
                                                            search_query=draft.english.clone()
                                                        />
                                                    }
                                                        .into_any()
                                                }
                                            }}
                                        </div>
                                    }
                                })
                                .collect_view()
                        }}
                        {move || {
                            (!drafts.get().is_empty())
                                .then(|| view! { <button type="submit">"Create all cards"</button> })
                        }}
                    </Form>
                }
                .into_any()
            })}
        </Transition>
    }
}

/// The read-only media + word preview shown above `EditCardPage`'s edit
/// form — pulled out of its view (pure decomposition, no behavior change),
/// since the two are only ever rendered together inside one
/// `.review-card` block.
#[component]
fn CardPreviewHeader(
    card_type: String,
    image_url: Option<String>,
    audio_url: Option<String>,
    video_url: Option<String>,
    youtube_url: Option<String>,
    target_text: String,
    // `sentence_translation` cards only — fills the same "prompt" role a
    // media_view would for every other card type.
    source_text: Option<String>,
    tags: Vec<String>,
    signed_in: bool,
) -> impl IntoView {
    let image_view = image_url.map(|url| view! { <img src=url alt="" /> });
    // image_to_audio: audio is the answer, not the prompt — same
    // prompt/reveal split ReviewPage's own card_type == "image_to_audio"
    // branch uses, and for the same reason (showing it alongside the image
    // up front would leak the answer before "Reveal"). Every other type
    // shows audio immediately, alongside image/video/youtube, since it's
    // part of *their* prompt.
    let audio_view = audio_url.map(|url| view! { <audio controls src=url></audio> });
    let (prompt_audio, answer_audio) = if card_type == "image_to_audio" {
        (None, audio_view)
    } else {
        (audio_view, None)
    };
    let video_view = video_url.map(|url| view! { <video controls src=url></video> });
    let youtube_view = youtube_url.map(youtube_embed);
    let source_view = source_text.map(|text| view! { <p>{text}</p> });
    let tags_display = tags.join(", ");
    let info = view! {
        {answer_audio}
        <div class="word-display"><ClickableWord text=target_text /></div>
        {(!tags.is_empty()).then(|| view! { <p>"Tags: " {tags_display}</p> })}
    };
    // A signed-in editor sees the word immediately — visual confirmation of
    // which card this is before the (possibly media-heavy) form below it. A
    // signed-out visitor instead gets the same reveal-then-show shape as
    // ReviewPage's forward direction: media is the prompt, the word is
    // hidden behind "Reveal". Browsing a card to self-test is open to
    // anyone; it's only *grading* (ReviewPage's Again/Hard/Good/Easy, which
    // writes to the Anki-derived SRS state) that requires an account —
    // there's no grading UI here at all.
    let word_preview = if signed_in {
        info.into_any()
    } else {
        view! {
            <details>
                <summary>"Reveal"</summary>
                {info}
            </details>
        }
        .into_any()
    };
    view! {
        <div class="review-card">
            {image_view}
            {prompt_audio}
            {video_view}
            {youtube_view}
            {source_view}
            {word_preview}
        </div>
    }
}

/// Thin wrapper around `DictionaryDetailsEditor` for `EditCardPage` — pulled
/// out of its view (pure decomposition, no behavior change). The
/// `get_word_definition` fetch stays in the parent (already sequential on
/// `detail` there, nothing to run in parallel by moving it here) — this
/// just takes the already-resolved result and builds the editor's
/// `*_initial` props from it.
#[component]
fn CardDictionarySection(
    target_text_signal: RwSignal<String>,
    existing_definition: Option<WordDefinition>,
    #[prop(default = false)] embedded: bool,
) -> impl IntoView {
    let first_example = existing_definition
        .as_ref()
        .and_then(|d| d.examples.first());
    view! {
        <DictionaryDetailsEditor
            target_text=target_text_signal.into()
            embedded=embedded
            part_of_speech_initial=existing_definition
                .as_ref()
                .and_then(|d| d.part_of_speech.clone())
                .unwrap_or_default()
            notes_initial=existing_definition
                .as_ref()
                .and_then(|d| d.notes.clone())
                .unwrap_or_default()
            english_translation_initial=existing_definition
                .as_ref()
                .and_then(|d| d.english_translation.clone())
                .unwrap_or_default()
            example_target_initial=first_example
                .map_or_default(|e| e.target_sentence.clone())
            example_gloss_initial=first_example
                .and_then(|e| e.gloss_sentence.clone())
                .unwrap_or_default()
            linked_words_initial=existing_definition
                .as_ref()
                .map_or_default(|d| {
                    d.linked_words
                        .iter()
                        .map(|l| l.target_text.clone())
                        .collect::<Vec<_>>()
                        .join(", ")
                })
        />
    }
}

/// `EditCardPage`'s multipart save form — pulled out of its view (pure
/// decomposition, no behavior change beyond what `card_refresh` below
/// fixes). Owns `chosen_image_url`/`audio_input`/`video_input` itself, the
/// same way `NewCardPage` already owns its own copies, since nothing
/// outside this form needs them.
///
/// `card_refresh` is `EditCardPage`'s `card` Resource-refetch signal,
/// wired to `<Form>`'s own `version` prop (bumped on every completed
/// submit). A plain `<form>` POST used to make this unnecessary — its
/// hard page reload re-fetched everything from scratch regardless. `<Form>`
/// instead redirect-follows via a client-side `navigate()`, which does
/// nothing here: saving redirects back to this same `/cards/{id}` route,
/// so `card`'s Resource (keyed only on the id, which hasn't changed) would
/// never refetch and the page would keep showing pre-save data — confirmed
/// live (a YouTube-link removal visibly failed to clear the embed after
/// Save, with the DB write itself having actually succeeded).
#[component]
fn CardEditForm(
    id: Uuid,
    target_text: String,
    source_text: Option<String>,
    tags: Vec<String>,
    card_type: String,
    two_way: bool,
    has_image: bool,
    has_audio: bool,
    has_video: bool,
    has_youtube: bool,
    target_text_signal: RwSignal<String>,
    card_refresh: RwSignal<usize>,
) -> impl IntoView {
    let audio_input: NodeRef<html::Input> = NodeRef::new();
    let video_input: NodeRef<html::Input> = NodeRef::new();
    let chosen_image_url: RwSignal<Option<String>> = RwSignal::new(None);
    let action = format!("/cards/{id}");
    let tags_value = tags.join(", ");
    let card_type_signal = RwSignal::new(card_type);
    let source_text_value = source_text.unwrap_or_default();
    view! {
        <Form
            method="post"
            action=action
            enctype="multipart/form-data".to_string()
            version=card_refresh
        >
            <label>
                {move || if card_type_signal.get() == "sentence_translation" {
                    "Target-language sentence"
                } else {
                    "Target-language word/phrase"
                }}
                <input
                    type="text"
                    name="target_text"
                    value=target_text
                    on:input=move |ev| target_text_signal.set(event_target_value(&ev))
                />
            </label>
            <label>"Tags (comma separated)" <input type="text" name="tags" value=tags_value /></label>
            <label>
                "Card type "
                <select
                    name="card_type"
                    on:change=move |ev| card_type_signal.set(event_target_value(&ev))
                >
                    {CARD_TYPES.iter().map(|(value, label)| {
                        view! { <option value=*value selected=move || card_type_signal.get() == *value>{*label}</option> }
                    }).collect_view()}
                </select>
            </label>
            {move || {
                if card_type_signal.get() == "sentence_translation" {
                    view! {
                        <label>
                            "Known-language sentence"
                            <input type="text" name="source_text" value=source_text_value.clone() />
                        </label>
                    }
                    .into_any()
                } else {
                    // The type's own fields, plus whatever the card already
                    // carries — so an attachment its type wouldn't normally
                    // offer (e.g. an image on an audio card, or a video on
                    // any non-video card) can still be seen and removed.
                    let fields = media_fields_for(&card_type_signal.get()).with_existing(
                        has_image,
                        has_audio,
                        has_video || has_youtube,
                    );
                    view! {
                        <MediaAttachmentFields
                            editing=true
                            chosen_image_url=chosen_image_url
                            audio_input=audio_input
                            video_input=video_input
                            has_image=has_image
                            has_audio=has_audio
                            has_video=has_video
                            has_youtube=has_youtube
                            fields=fields
                        />
                    }
                    .into_any()
                }
            }}
            <label>
                <input type="checkbox" name="two_way" checked=two_way />
                "Two-way: also review back → front, scheduled independently"
            </label>
            <button type="submit">"Save"</button>
        </Form>
    }
}

/// The "Decks" section of `EditCardPage` — pulled out of its view (pure
/// decomposition, no behavior change). `decks` is created in the parent
/// and passed in rather than fetched here: `EditCardPage` creates it before
/// the per-card `Suspend` so it loads in parallel with `card`/`auth` —
/// fetching it here instead would serialize it behind `card` resolving
/// first.
#[component]
fn DeckAssignmentSection(
    card_id: Uuid,
    deck_ids: Vec<Uuid>,
    signed_in: bool,
    decks: Resource<Result<Vec<Deck>, ServerFnError>>,
    toggle_deck: ServerAction<AddCardToDeck>,
    untoggle_deck: ServerAction<RemoveCardFromDeck>,
) -> impl IntoView {
    view! {
        <div class="card-section">
            <p class="card-section-heading">"Decks"</p>
            <Transition fallback=|| view! { <p>"Loading decks…"</p> }>
            {move || {
                let deck_ids = deck_ids.clone();
                Suspend::new(async move {
                    match decks.await {
                        Ok(decks) if signed_in => decks
                            .into_iter()
                            .map(|deck| {
                                let in_deck = deck_ids.contains(&deck.id);
                                let deck_id = deck.id;
                                view! {
                                    <label>
                                        <input
                                            type="checkbox"
                                            checked=in_deck
                                            on:change=move |ev| {
                                                if event_target_checked(&ev) {
                                                    toggle_deck.dispatch(AddCardToDeck { deck_id, card_id });
                                                } else {
                                                    untoggle_deck.dispatch(RemoveCardFromDeck { deck_id, card_id });
                                                }
                                            }
                                        />
                                        {deck.name}
                                    </label>
                                }
                            })
                            .collect_view()
                            .into_any(),
                        Ok(decks) => {
                            let names: Vec<_> = decks
                                .into_iter()
                                .filter(|d| deck_ids.contains(&d.id))
                                .map(|d| d.name)
                                .collect();
                            if names.is_empty() {
                                view! { <p>"Not in any deck."</p> }.into_any()
                            } else {
                                view! { <p>{names.join(", ")}</p> }.into_any()
                            }
                        }
                        Err(e) => view! { <p>"Error: " {e.to_string()}</p> }.into_any(),
                    }
                })
            }}
            </Transition>
        </div>
    }
}

/// The "Grammar pages" section of `EditCardPage` — pulled out of its view
/// (pure decomposition, no behavior change). Same parallel-fetch reasoning
/// as `DeckAssignmentSection`: `pages` is created in the parent and passed
/// in, not fetched here.
#[component]
fn PageAssignmentSection(
    card_id: Uuid,
    page_ids: Vec<Uuid>,
    signed_in: bool,
    pages: Resource<Result<Vec<PageTreeNode>, ServerFnError>>,
    toggle_page: ServerAction<AddPageToCard>,
    untoggle_page: ServerAction<RemovePageFromCard>,
) -> impl IntoView {
    view! {
        <div class="card-section">
            <p class="card-section-heading">"Grammar pages"</p>
            <Transition fallback=|| view! { <p>"Loading pages…"</p> }>
            {move || {
                let page_ids = page_ids.clone();
                Suspend::new(async move {
                    match pages.await {
                        Ok(pages) if signed_in => {
                            let mut labeled: Vec<_> = pages
                                .iter()
                                .map(|p| (p.id, page_path_label(&pages, p.id)))
                                .collect();
                            labeled.sort_by(|a, b| a.1.cmp(&b.1));
                            labeled
                                .into_iter()
                                .map(|(page_id, label)| {
                                    let on_page = page_ids.contains(&page_id);
                                    view! {
                                        <label>
                                            <input
                                                type="checkbox"
                                                checked=on_page
                                                on:change=move |ev| {
                                                    if event_target_checked(&ev) {
                                                        toggle_page.dispatch(AddPageToCard { card_id, page_id });
                                                    } else {
                                                        untoggle_page.dispatch(RemovePageFromCard { card_id, page_id });
                                                    }
                                                }
                                            />
                                            {label}
                                        </label>
                                    }
                                })
                                .collect_view()
                                .into_any()
                        }
                        Ok(pages) => {
                            let labels: Vec<_> = pages
                                .iter()
                                .filter(|p| page_ids.contains(&p.id))
                                .map(|p| page_path_label(&pages, p.id))
                                .collect();
                            if labels.is_empty() {
                                view! { <p>"Not linked to any grammar page."</p> }.into_any()
                            } else {
                                view! { <p>{labels.join(", ")}</p> }.into_any()
                            }
                        }
                        Err(e) => view! { <p>"Error: " {e.to_string()}</p> }.into_any(),
                    }
                })
            }}
            </Transition>
        </div>
    }
}

fn link_type_label(value: &str) -> &'static str {
    LINK_TYPES
        .iter()
        .find(|(v, _, _)| *v == value)
        .map_or("Unknown", |(_, label, _)| label)
}

fn link_type_is_directional(value: &str) -> bool {
    LINK_TYPES
        .iter()
        .find(|(v, _, _)| *v == value)
        .is_some_and(|(_, _, directional)| *directional)
}

/// The "Related cards" section of `EditCardPage` — typed links to other
/// specific cards (minimal pairs, back-chain steps, sound-spelling
/// correspondences), distinct from the shared-label grouping tags/decks/
/// pages already provide. See `cards::LINK_TYPES` for the known types and
/// which one is directional. Live-search-as-you-type re-fetches on every
/// keystroke rather than debouncing, same precedent as the wiki sidebar's
/// page search — fine at this app's scale.
#[component]
fn CardLinksSection(
    card_id: Uuid,
    linked_cards: Vec<CardLink>,
    signed_in: bool,
    add_link: ServerAction<AddCardLink>,
    remove_link: ServerAction<RemoveCardLink>,
) -> impl IntoView {
    let link_type = RwSignal::new(LINK_TYPES[0].0.to_string());
    // Only consulted for the one directional link type — which card goes
    // in `card_id` vs `linked_card_id` on dispatch.
    let comes_before = RwSignal::new(true);
    let search_query = RwSignal::new(String::new());
    let search_results = Resource::new(
        move || search_query.get(),
        move |q| async move {
            let q = q.trim().to_string();
            if q.is_empty() {
                Ok(Vec::new())
            } else {
                search_cards(q, card_id).await
            }
        },
    );

    // Computed from linked_cards by reference before the list below
    // consumes it, so the legend reflects exactly what's in the list —
    // not a separate query that could drift from it.
    let legend = LINK_TYPES
        .iter()
        .map(|(value, label, _)| {
            let count = linked_cards
                .iter()
                .filter(|l| l.link_type == *value)
                .count();
            view! { <span class="link-type-count">{*label}" "<em>{count}</em></span> }
        })
        .collect_view();

    let links_list = if linked_cards.is_empty() {
        view! { <p class="card-links-empty">"Not linked to any other card."</p> }.into_any()
    } else {
        view! {
            <ul class="card-links-list">
                {linked_cards
                    .into_iter()
                    .map(|link| {
                        let label = link_type_label(&link.link_type);
                        let arrow = if link_type_is_directional(&link.link_type) {
                            if link.is_source { "→ " } else { "← " }
                        } else {
                            ""
                        };
                        let linked_card_id = link.linked_card_id;
                        let remove_link_type = link.link_type.clone();
                        view! {
                            <li>
                                <span class="link-arrow">{arrow}</span>
                                <span class="link-word">{link.target_text}</span>
                                <span class="link-type-badge">{label}</span>
                                {signed_in.then(|| {
                                    let remove_link_type = remove_link_type.clone();
                                    view! {
                                        " "
                                        <button
                                            type="button"
                                            on:click=move |_| {
                                                remove_link.dispatch(RemoveCardLink {
                                                    card_id,
                                                    linked_card_id,
                                                    link_type: remove_link_type.clone(),
                                                });
                                            }
                                        >
                                            "Remove"
                                        </button>
                                    }
                                })}
                            </li>
                        }
                    })
                    .collect_view()}
            </ul>
        }
        .into_any()
    };

    let add_form = signed_in.then(|| {
        view! {
            <div class="card-links-add">
                <label>
                    "Link type "
                    <select
                        prop:value=move || link_type.get()
                        on:change=move |ev| link_type.set(event_target_value(&ev))
                    >
                        {LINK_TYPES.iter().map(|(value, label, _)| {
                            view! { <option value=*value>{*label}</option> }
                        }).collect_view()}
                    </select>
                </label>
                {move || link_type_is_directional(&link_type.get()).then(|| view! {
                    <span>
                        <label>
                            <input
                                type="radio"
                                name="card-link-direction"
                                prop:checked=move || comes_before.get()
                                on:change=move |_| comes_before.set(true)
                            />
                            "This card comes before the one I pick"
                        </label>
                        " "
                        <label>
                            <input
                                type="radio"
                                name="card-link-direction"
                                prop:checked=move || !comes_before.get()
                                on:change=move |_| comes_before.set(false)
                            />
                            "Comes after"
                        </label>
                    </span>
                })}
                <br />
                <input
                    type="search"
                    placeholder="Search cards to link…"
                    aria-label="Search cards to link"
                    prop:value=move || search_query.get()
                    on:input=move |ev| search_query.set(event_target_value(&ev))
                />
                <Transition fallback=|| ()>
                    {move || Suspend::new(async move {
                        match search_results.await {
                            Ok(results) => results
                                .into_iter()
                                .map(|result| {
                                    let picked_id = result.id;
                                    view! {
                                        <button
                                            type="button"
                                            on:click=move |_| {
                                                let (from, to) = if comes_before.get() {
                                                    (card_id, picked_id)
                                                } else {
                                                    (picked_id, card_id)
                                                };
                                                add_link.dispatch(AddCardLink {
                                                    card_id: from,
                                                    linked_card_id: to,
                                                    link_type: link_type.get(),
                                                });
                                                search_query.set(String::new());
                                            }
                                        >
                                            {result.target_text.clone()}
                                        </button>
                                    }
                                })
                                .collect_view()
                                .into_any(),
                            Err(e) => view! { <p>"Error: " {e.to_string()}</p> }.into_any(),
                        }
                    })}
                </Transition>
            </div>
        }
    });

    view! {
        <div class="card-section">
            <p class="card-section-heading">"Related cards"</p>
            <div class="card-links-legend">{legend}</div>
            {links_list}
            {add_form}
        </div>
    }
}

/// The delete button + its own dispatch error — pulled out of
/// `EditCardPage`'s view (pure decomposition, no behavior change). The
/// `delete` action's navigate-on-success `Effect` stays in the parent,
/// exactly as today — it doesn't live next to this form there either.
#[component]
fn DeleteCardSection(card_id: Uuid, delete: ServerAction<DeleteCard>) -> impl IntoView {
    let armed = RwSignal::new(false);
    view! {
        <ActionForm action=delete>
            <input type="hidden" name="card_id" value=card_id.to_string() />
            {confirm_button("Delete card", armed)}
        </ActionForm>
        {move || {
            delete.value().get().and_then(Result::err).map(|e| {
                view! { <p>"Error: " {e.to_string()}</p> }
            })
        }}
    }
}

#[component]
fn EditCardPage() -> impl IntoView {
    let auth = Resource::new(|| (), |()| current_user_name());
    let params = use_params_map();
    let card_id = move || {
        params
            .read()
            .get("id")
            .and_then(|id| Uuid::parse_str(&id).ok())
    };

    // Bumped by `CardEditForm`'s `<Form version=card_refresh>` on every
    // completed save — see that component's doc comment for why this is
    // needed now that saving no longer hard-reloads the page.
    let card_refresh = RwSignal::new(0usize);
    let add_link = ServerAction::<AddCardLink>::new();
    let remove_link = ServerAction::<RemoveCardLink>::new();
    // Unlike deck/page checkboxes (whose checked-ness falls back on native
    // DOM state after a click, so they never needed this), the "Related
    // cards" list is plain rendered content re-derived from `card` each
    // time — it has no such fallback, so add_link/remove_link's own
    // version signals are folded into this Resource's key too, same
    // precedent as ReviewPage keying its queue on `grade.version()`.
    let card = Resource::new(
        move || {
            (
                card_id(),
                card_refresh.get(),
                add_link.version().get(),
                remove_link.version().get(),
            )
        },
        // The word's dictionary entry is fetched here, inside the
        // Resource, rather than with a bare `.await` in the `Suspend`
        // below: a Resource's value is serialized into the server-rendered
        // page and reused by the client, but a plain server-fn call inside
        // `Suspend` is re-run (a real network request) while the client is
        // mid-hydration, so the client's view of the page resolves later
        // than the server's and the two disagree about where the markers
        // are. CI reproduced the resulting "expected a marker node" panic
        // on every card page (hydration.spec.ts).
        |(id, ..)| async move {
            let Some(id) = id else {
                return Ok::<_, ServerFnError>(None);
            };
            let Some(detail) = get_card(id).await? else {
                return Ok(None);
            };
            let definition = get_word_definition(detail.target_text.clone())
                .await
                .ok()
                .flatten();
            Ok(Some((detail, definition)))
        },
    );
    let decks = Resource::new(|| (), |()| list_decks());
    let pages = Resource::new(|| (), |()| list_page_tree());

    let delete = ServerAction::<DeleteCard>::new();
    let toggle_deck = ServerAction::<AddCardToDeck>::new();
    let untoggle_deck = ServerAction::<RemoveCardFromDeck>::new();
    let toggle_page = ServerAction::<AddPageToCard>::new();
    let untoggle_page = ServerAction::<RemovePageFromCard>::new();

    let navigate = use_navigate();
    Effect::new(move |_| {
        // Was `.is_some()` — true on a *failed* delete too, so the page
        // navigated away and silently hid the error. Only a real success
        // should leave this page.
        if matches!(delete.value().get(), Some(Ok(()))) {
            navigate("/", leptos_router::NavigateOptions::default());
        }
    });

    view! {
        <h1>"Card"</h1>
        {move || form_error_banner()}
        <Transition fallback=|| view! { <p>"Loading…"</p> }>
            {move || Suspend::new(async move {
                let Some(id) = card_id() else {
                    return view! { <p>"Invalid card."</p> }.into_any();
                };
                let signed_in = auth.await.ok().flatten().is_some();
                match card.await {
                    Ok(None) => view! { <p>"Card not found."</p> }.into_any(),
                    Err(e) => view! { <p>"Error: " {e.to_string()}</p> }.into_any(),
                    Ok(Some((detail, existing_definition))) => {
                        let deck_ids = detail.deck_ids.clone();
                        let page_ids = detail.page_ids.clone();

                        // Tracks the input's *current* value reactively, so
                        // the "Dictionary details" editor below always saves
                        // against whatever's actually typed — including a
                        // just-edited rename not yet submitted — rather than
                        // the stale value this page loaded with.
                        let target_text_signal = RwSignal::new(detail.target_text.clone());

                        // Every child component here returns `impl IntoView`,
                        // not `AnyView` — fine individually, but composing
                        // all seven nested types inline into this one view!
                        // overflowed rustc's query-depth limit in a release
                        // build (confirmed live: "queries overflow the depth
                        // limit!", naming this exact closure). `.into_any()`
                        // on each caps the type at this boundary instead of
                        // inlining it further — same fix already used by
                        // `wiki_sidebar`/`wiki_tree_level` above for the same
                        // failure mode, see that doc comment for the history.
                        let preview = view! {
                            <CardPreviewHeader
                                card_type=detail.card_type.clone()
                                image_url=detail.image_url.clone()
                                audio_url=detail.audio_url.clone()
                                video_url=detail.video_url.clone()
                                youtube_url=detail.youtube_url.clone()
                                target_text=detail.target_text.clone()
                                source_text=detail.source_text.clone()
                                tags=detail.tags.clone()
                                signed_in=signed_in
                            />
                        }
                        .into_any();
                        let dictionary_editor = signed_in.then(|| {
                            view! {
                                <CardDictionarySection
                                    target_text_signal=target_text_signal
                                    existing_definition=existing_definition
                                />
                            }
                            .into_any()
                        });
                        let edit_form = signed_in.then(|| {
                            view! {
                                <CardEditForm
                                    id=id
                                    target_text=detail.target_text.clone()
                                    source_text=detail.source_text.clone()
                                    tags=detail.tags.clone()
                                    card_type=detail.card_type.clone()
                                    two_way=detail.two_way
                                    has_image=detail.image_url.is_some()
                                    has_audio=detail.audio_url.is_some()
                                    has_video=detail.video_url.is_some()
                                    has_youtube=detail.youtube_url.is_some()
                                    target_text_signal=target_text_signal
                                    card_refresh=card_refresh
                                />
                            }
                            .into_any()
                        });
                        let deck_section = view! {
                            <DeckAssignmentSection
                                card_id=id
                                deck_ids=deck_ids
                                signed_in=signed_in
                                decks=decks
                                toggle_deck=toggle_deck
                                untoggle_deck=untoggle_deck
                            />
                        }
                        .into_any();
                        let page_section = view! {
                            <PageAssignmentSection
                                card_id=id
                                page_ids=page_ids
                                signed_in=signed_in
                                pages=pages
                                toggle_page=toggle_page
                                untoggle_page=untoggle_page
                            />
                        }
                        .into_any();
                        let links_section = view! {
                            <CardLinksSection
                                card_id=id
                                linked_cards=detail.linked_cards.clone()
                                signed_in=signed_in
                                add_link=add_link
                                remove_link=remove_link
                            />
                        }
                        .into_any();
                        let delete_form = signed_in.then(|| {
                            view! { <DeleteCardSection card_id=id delete=delete /> }.into_any()
                        });
                        let sign_in_prompt = (!signed_in).then(|| {
                            view! { <p><A href="/login">"Sign in"</A>" to edit this card."</p> }
                                .into_any()
                        });

                        view! {
                            {preview}
                            {edit_form}
                            {dictionary_editor}
                            {deck_section}
                            {page_section}
                            {links_section}
                            {delete_form}
                            {sign_in_prompt}
                        }
                        .into_any()
                    }
                }
            })}
        </Transition>
    }
}

#[component]
fn DecksPage() -> impl IntoView {
    let auth = Resource::new(|| (), |()| current_user_name());
    let create = ServerAction::<CreateDeck>::new();
    let rename = ServerAction::<RenameDeck>::new();
    let delete = ServerAction::<DeleteDeck>::new();
    let tags = Resource::new(|| (), |()| list_tags());
    let decks = Resource::new(
        move || {
            (
                create.version().get(),
                rename.version().get(),
                delete.version().get(),
            )
        },
        |_| list_decks(),
    );

    view! {
        <h1>"Decks"</h1>
        <p class="page-intro">
            "Group cards for focused review — a deck's cards show up in Review and in the card list's deck filter."
        </p>
        <Transition fallback=|| view! { <p>"Loading…"</p> }>
            {move || Suspend::new(async move {
                let signed_in = auth.await.ok().flatten().is_some();
                let create_form = signed_in.then(|| {
                    view! {
                        <ActionForm action=create>
                            <label>"New deck name" <input type="text" name="name" /></label>
                            <label>
                                "Group by tag (optional)"
                                <select name="group_by_tag">
                                    <option value="">"Don't group — start empty"</option>
                                    <Transition fallback=|| ()>
                                        {move || Suspend::new(async move {
                                            tags.await.unwrap_or_default().into_iter().map(|tag| {
                                                view! { <option value=tag.clone()>{tag.clone()}</option> }
                                            }).collect_view()
                                        })}
                                    </Transition>
                                </select>
                            </label>
                            <button type="submit">"Create"</button>
                        </ActionForm>
                        {move || {
                            create.value().get().and_then(Result::err).map(|e| {
                                view! { <p>"Error: " {e.to_string()}</p> }
                            })
                        }}
                    }
                });
                match decks.await {
                    Ok(decks) if decks.is_empty() => {
                        view! { {create_form} <p>"No decks yet."</p> }.into_any()
                    }
                    Ok(decks) => view! {
                        {create_form}
                        <ul class="deck-cabinet">
                            {decks
                                .into_iter()
                                .map(|deck| {
                                    let href = format!("/?deck={}", deck.id);
                                    let deck_id = deck.id;
                                    let name_value = deck.name.clone();
                                    let peek_card = deck
                                        .sample_word
                                        .clone()
                                        .map(|word| view! { <div class="peek-card">{word}</div> });
                                    let manage = signed_in.then(|| {
                                        let delete_armed = RwSignal::new(false);
                                        view! {
                                            <div class="manage">
                                                <ActionForm action=rename>
                                                    <input type="hidden" name="deck_id" value=deck_id.to_string() />
                                                    <input type="text" name="name" value=name_value />
                                                    <button type="submit">"Rename"</button>
                                                </ActionForm>
                                                <ActionForm action=delete>
                                                    <input type="hidden" name="deck_id" value=deck_id.to_string() />
                                                    {confirm_button("Delete", delete_armed)}
                                                </ActionForm>
                                            </div>
                                        }
                                    });
                                    view! {
                                        <li>
                                            {peek_card}
                                            <div class="label-holder"><a href=href>{deck.name}</a></div>
                                            <div class="pull"></div>
                                            {manage}
                                        </li>
                                    }
                                })
                                .collect_view()}
                        </ul>
                        // rename/delete are one ServerAction shared across every
                        // row's form, so their feedback is page-level, not
                        // per-row — correct given today's layout, worth
                        // revisiting if Phase B gives each row its own action.
                        {move || {
                            rename.value().get().and_then(Result::err).map(|e| {
                                view! { <p>"Error renaming deck: " {e.to_string()}</p> }
                            })
                        }}
                        {move || {
                            delete.value().get().and_then(Result::err).map(|e| {
                                view! { <p>"Error deleting deck: " {e.to_string()}</p> }
                            })
                        }}
                    }
                    .into_any(),
                    Err(e) => view! { <p>"Error: " {e.to_string()}</p> }.into_any(),
                }
            })}
        </Transition>
    }
}

#[component]
fn ReviewPage() -> impl IntoView {
    let auth = Resource::new(|| (), |()| current_user_name());
    let order = RwSignal::new(ReviewOrderInput::DueDate);
    let deck_filter = RwSignal::new(None::<Uuid>);
    let tag_filter = RwSignal::new(None::<String>);
    let decks = Resource::new(|| (), |()| list_decks());
    let tags = Resource::new(|| (), |()| list_tags());
    let grade = ServerAction::<GradeCard>::new();

    let queue = Resource::new(
        move || {
            (
                deck_filter.get(),
                tag_filter.get(),
                order.get(),
                grade.version().get(),
            )
        },
        |(deck_id, tag, order, _)| review_queue(deck_id, tag, order),
    );

    view! {
        <h1>"Review"</h1>
        <div>
            <label>
                "Filter by deck "
                <select on:change=move |ev| {
                    let value = event_target_value(&ev);
                    deck_filter.set(Uuid::parse_str(&value).ok());
                }>
                    <option value="">"All decks"</option>
                    <Transition fallback=|| ()>
                        {move || Suspend::new(async move {
                            decks.await.unwrap_or_default().into_iter().map(|deck| {
                                view! { <option value=deck.id.to_string()>{deck.name}</option> }
                            }).collect_view()
                        })}
                    </Transition>
                </select>
            </label>
            " "
            <label>
                "Filter by tag "
                <select on:change=move |ev| {
                    let value = event_target_value(&ev);
                    tag_filter.set(if value.is_empty() { None } else { Some(value) });
                }>
                    <option value="">"All tags"</option>
                    <Transition fallback=|| ()>
                        {move || Suspend::new(async move {
                            tags.await.unwrap_or_default().into_iter().map(|tag| {
                                view! { <option value=tag.clone()>{tag.clone()}</option> }
                            }).collect_view()
                        })}
                    </Transition>
                </select>
            </label>
            " "
            <label>
                "Order "
                <select on:change=move |ev| {
                    order.set(match event_target_value(&ev).as_str() {
                        "random" => ReviewOrderInput::Random,
                        "hardest" => ReviewOrderInput::HardestFirst,
                        _ => ReviewOrderInput::DueDate,
                    });
                }>
                    <option value="due">"Due date"</option>
                    <option value="random">"Random"</option>
                    <option value="hardest">"Hardest first"</option>
                </select>
            </label>
        </div>
        <Transition fallback=|| view! { <p>"Loading…"</p> }>
            {move || Suspend::new(async move {
                if auth.await.ok().flatten().is_none() {
                    return view! { <Redirect path="/login"/> }.into_any();
                }
                match queue.await {
                    Err(e) => view! { <p>"Error: " {e.to_string()}</p> }.into_any(),
                    Ok(q) => {
                        let counts = view! {
                            <p>
                                {q.due_review_count} " due · " {q.new_available_today} " new available today"
                            </p>
                        };
                        let mut queued = q.cards.into_iter();
                        let first = queued.next();
                        // The next card's image is fetched now, hidden, while this
                        // one is being answered — so grading moves to a card whose
                        // image is already in the browser's cache instead of
                        // waiting on the network.
                        let preload = queued
                            .next()
                            .and_then(|next| next.thumb_url.or(next.image_url))
                            .map(|url| view! {
                                <img src=url alt="" hidden=true aria-hidden="true" decoding="async" />
                            });
                        match first {
                            None => view! { {counts} <p>"Nothing due. Nice."</p> }.into_any(),
                            Some(card) => {
                                let card_id = card.id;
                                // Same preview-first choice as the card grid.
                                let review_image = card.thumb_url.clone().or_else(|| card.image_url.clone());
                                let direction = card.direction;
                                // image_to_audio is the one type where the
                                // generic media_view below would be wrong, not
                                // just incomplete: it renders every set media
                                // field together in whichever slot (prompt or
                                // reveal) gets media_view whole, but here image
                                // is specifically the prompt and audio is
                                // specifically the (otherwise hidden) answer —
                                // showing both together up front would leak the
                                // answer before "Reveal". sentence_translation
                                // has no media at all (source_text fills the
                                // same slot media_view would), which the
                                // generic path already does handle inline below.
                                let prompt_and_answer = if card.card_type == "image_to_audio" {
                                    let image = review_image.map(|url| view! { <img src=url alt="" decoding="async" /> });
                                    let audio = card
                                        .audio_url
                                        .map(|url| view! { <audio controls src=url></audio> });
                                    match direction {
                                        DirectionInput::Forward => view! {
                                            {image}
                                            <details>
                                                <summary>"Reveal"</summary>
                                                {audio}
                                                <div class="word-display"><ClickableWord text=card.target_text /></div>
                                            </details>
                                        }
                                        .into_any(),
                                        DirectionInput::Reverse => view! {
                                            <div class="word-display"><ClickableWord text=card.target_text /></div>
                                            <details>
                                                <summary>"Reveal"</summary>
                                                {image}
                                                {audio}
                                            </details>
                                        }
                                        .into_any(),
                                    }
                                } else {
                                    let media_view = if card.card_type == "sentence_translation" {
                                        view! { <p>{card.source_text.unwrap_or_default()}</p> }
                                            .into_any()
                                    } else {
                                        view! {
                                            {review_image.map(|url| view! { <img src=url alt="" decoding="async" /> })}
                                            {card.audio_url.map(|url| view! { <audio controls src=url></audio> })}
                                            {card.video_url.map(|url| view! { <video controls src=url></video> })}
                                            {card.youtube_url.map(youtube_embed)}
                                        }
                                        .into_any()
                                    };
                                    // Forward: media is the prompt, target_text
                                    // the answer. Reverse (two-way cards only):
                                    // the same card, but target_text is the
                                    // prompt and media is the answer — this slot
                                    // is independently scheduled from the
                                    // forward one.
                                    match direction {
                                        DirectionInput::Forward => view! {
                                            {media_view}
                                            <details>
                                                <summary>"Reveal"</summary>
                                                <div class="word-display"><ClickableWord text=card.target_text /></div>
                                            </details>
                                        }
                                        .into_any(),
                                        DirectionInput::Reverse => view! {
                                            <div class="word-display"><ClickableWord text=card.target_text /></div>
                                            <details>
                                                <summary>"Reveal"</summary>
                                                {media_view}
                                            </details>
                                        }
                                        .into_any(),
                                    }
                                };
                                view! {
                                    {counts}
                                    <div class="review-card">
                                        {prompt_and_answer}
                                        <div class="review-grades">
                                            <button on:click=move |_| {
                                                grade.dispatch(GradeCard { card_id, grade: GradeInput::Again, direction });
                                            }>"Again"</button>
                                            <button on:click=move |_| {
                                                grade.dispatch(GradeCard { card_id, grade: GradeInput::Hard, direction });
                                            }>"Hard"</button>
                                            <button on:click=move |_| {
                                                grade.dispatch(GradeCard { card_id, grade: GradeInput::Good, direction });
                                            }>"Good"</button>
                                            <button on:click=move |_| {
                                                grade.dispatch(GradeCard { card_id, grade: GradeInput::Easy, direction });
                                            }>"Easy"</button>
                                        </div>
                                    </div>
                                    {preload}
                                }
                                .into_any()
                            }
                        }
                    }
                }
            })}
        </Transition>
    }
}

#[component]
fn StatsPage() -> impl IntoView {
    let auth = Resource::new(|| (), |()| current_user_name());
    let stats = Resource::new(|| (), |()| user_stats());

    view! {
        <h1>"Stats"</h1>
        <Transition fallback=|| view! { <p>"Loading…"</p> }>
            {move || Suspend::new(async move {
                if auth.await.ok().flatten().is_none() {
                    return view! { <Redirect path="/login"/> }.into_any();
                }
                match stats.await {
                    Err(e) => view! { <p>"Error: " {e.to_string()}</p> }.into_any(),
                    Ok(s) => view! {
                        <ul class="ledger">
                            <li>{s.total_cards} " cards in the shared pool"</li>
                            <li>{s.due_now} " due right now"</li>
                            <li>{s.reviews_today} " reviews logged today"</li>
                            <li>{s.current_streak_days} " day streak"</li>
                        </ul>
                        <h2>"Cards you find hard"</h2>
                        {if s.hardest_cards.is_empty() {
                            view! { <p>"None yet — nice."</p> }.into_any()
                        } else {
                            view! {
                                <ul class="ledger">
                                    {s.hardest_cards
                                        .into_iter()
                                        .map(|c| {
                                            let href = format!("/cards/{}", c.id);
                                            view! {
                                                <li>
                                                    <A href=href>
                                                        {c.target_text} " — " {c.lapses} " lapses, difficulty "
                                                        {format!("{:.2}", c.difficulty)}
                                                    </A>
                                                </li>
                                            }
                                        })
                                        .collect_view()}
                                </ul>
                            }
                            .into_any()
                        }}
                    }
                    .into_any(),
                }
            })}
        </Transition>
    }
}

#[component]
fn SettingsPage() -> impl IntoView {
    let auth = Resource::new(|| (), |()| current_user_name());
    let set_limit = ServerAction::<SetDailyNewCardLimit>::new();
    let limit = Resource::new(
        move || set_limit.version().get(),
        |_| crate::account::get_daily_new_card_limit(),
    );

    view! {
        <h1>"Settings"</h1>
        <p class="page-intro">"Tune how your own review sessions pace themselves."</p>
        <Transition fallback=|| view! { <p>"Loading…"</p> }>
            {move || Suspend::new(async move {
                if auth.await.ok().flatten().is_none() {
                    return view! { <Redirect path="/login"/> }.into_any();
                }
                let current = limit.await.ok().flatten();
                view! {
                    <ActionForm action=set_limit>
                        <label>
                            "New cards per day (blank = unlimited)"
                            <input
                                type="number"
                                name="limit"
                                min="0"
                                value=current.map_or_default(|n| n.to_string())
                            />
                        </label>
                        <button type="submit">"Save"</button>
                    </ActionForm>
                    {move || {
                        set_limit.value().get().map(|result| match result {
                            Ok(()) => view! { <p>"Saved."</p> }.into_any(),
                            Err(e) => view! { <p>"Error: " {e.to_string()}</p> }.into_any(),
                        })
                    }}
                }
                .into_any()
            })}
        </Transition>
    }
}

#[component]
fn AccountPage() -> impl IntoView {
    let auth = Resource::new(|| (), |()| current_user_name());
    let update_name = ServerAction::<UpdateName>::new();
    let update_email = ServerAction::<UpdateEmail>::new();
    let change_password = ServerAction::<ChangePassword>::new();
    let create_invite = ServerAction::<CreateInvite>::new();
    // Re-fetched after either name or email actually saves, so the forms
    // below reflect the new value rather than the stale one they were
    // first loaded with.
    let profile = Resource::new(
        move || (update_name.version().get(), update_email.version().get()),
        |_| current_profile(),
    );

    // Changing the password revokes every session server-side (see
    // account::change_password), so the only sane place left to land is
    // the login page — same message LoginPage already shows after a
    // password-reset redemption.
    Effect::new(move |_| {
        if matches!(change_password.value().get(), Some(Ok(()))) {
            reload_to("/login?reset=success");
        }
    });

    view! {
        <h1>"Account"</h1>
        <Transition fallback=|| view! { <p>"Loading…"</p> }>
            {move || Suspend::new(async move {
                if auth.await.ok().flatten().is_none() {
                    return view! { <Redirect path="/login"/> }.into_any();
                }
                let current = profile.await.ok();
                let name_value = current.as_ref().map_or_default(|p| p.name.clone());
                let email_value = current.as_ref().map_or_default(|p| p.email.clone());

                view! {
                    <h2>"Name"</h2>
                    <ActionForm action=update_name>
                        <label>"Name" <input type="text" name="name" value=name_value /></label>
                        <button type="submit">"Save"</button>
                    </ActionForm>
                    {move || {
                        update_name.value().get().map(|result| match result {
                            Ok(()) => view! { <p>"Saved."</p> }.into_any(),
                            Err(e) => view! { <p>"Error: " {e.to_string()}</p> }.into_any(),
                        })
                    }}

                    <h2>"Email"</h2>
                    <ActionForm action=update_email>
                        <label>
                            "New email"
                            <input type="email" name="new_email" value=email_value />
                        </label>
                        <label>
                            "Current password"
                            <input type="password" name="current_password" />
                        </label>
                        <button type="submit">"Save"</button>
                    </ActionForm>
                    {move || {
                        update_email.value().get().map(|result| match result {
                            Ok(()) => view! { <p>"Saved. Sign in with your new email next time."</p> }.into_any(),
                            Err(e) => view! { <p>"Error: " {e.to_string()}</p> }.into_any(),
                        })
                    }}

                    <h2>"Password"</h2>
                    <ActionForm action=change_password>
                        <label>
                            "Current password"
                            <input type="password" name="current_password" />
                        </label>
                        <label>"New password" <input type="password" name="new_password" /></label>
                        <label>
                            "Confirm new password"
                            <input type="password" name="confirm_password" />
                        </label>
                        <button type="submit">"Change password"</button>
                    </ActionForm>
                    {move || {
                        change_password.value().get().and_then(Result::err).map(|e| {
                            view! { <p>"Error: " {e.to_string()}</p> }
                        })
                    }}

                    <h2>"Invite a friend"</h2>
                    <p>
                        "Signup is invite-only. Any signed-in user can send an invite — "
                        "it emails them a signup link that expires in 7 days."
                    </p>
                    <ActionForm action=create_invite>
                        <label>"Their email" <input type="email" name="email" /></label>
                        <button type="submit">"Send invite"</button>
                    </ActionForm>
                    {move || {
                        create_invite.value().get().map(|result| match result {
                            Ok(()) => view! { <p>"Invite sent."</p> }.into_any(),
                            Err(e) => view! { <p>"Error: " {e.to_string()}</p> }.into_any(),
                        })
                    }}
                }
                .into_any()
            })}
        </Transition>
    }
}

#[cfg(test)]
mod tests {
    use super::parse_bulk_line;

    #[test]
    fn parses_a_plain_line() {
        assert_eq!(
            parse_bulk_line("dog,perro"),
            Some(("dog".to_string(), "perro".to_string()))
        );
    }

    #[test]
    fn trims_whitespace_on_both_sides() {
        assert_eq!(
            parse_bulk_line("  dog , perro  "),
            Some(("dog".to_string(), "perro".to_string()))
        );
    }

    #[test]
    fn keeps_a_second_comma_as_part_of_the_target_phrase() {
        assert_eq!(
            parse_bulk_line("hello, how are you,hola, ¿cómo estás?"),
            Some((
                "hello".to_string(),
                "how are you,hola, ¿cómo estás?".to_string()
            ))
        );
    }

    #[test]
    fn rejects_a_line_with_no_comma() {
        assert_eq!(parse_bulk_line("just one word"), None);
    }

    #[test]
    fn rejects_a_line_with_an_empty_side() {
        assert_eq!(parse_bulk_line(",perro"), None);
        assert_eq!(parse_bulk_line("dog,"), None);
        assert_eq!(parse_bulk_line(" , "), None);
    }

    #[test]
    fn rejects_an_empty_line() {
        assert_eq!(parse_bulk_line(""), None);
    }
}

#[cfg(test)]
mod media_fields_tests {
    use super::*;

    fn offered(card_type: &str) -> (bool, bool, bool) {
        let f = media_fields_for(card_type);
        (f.image, f.audio, f.video)
    }

    #[test]
    fn each_card_type_offers_only_its_own_media_fields() {
        assert_eq!(offered("image_to_target"), (true, false, false));
        assert_eq!(offered("sound_to_written"), (false, true, false));
        assert_eq!(offered("image_to_audio"), (true, true, false));
        assert_eq!(offered("video_to_written"), (false, false, true));
    }

    #[test]
    fn only_the_video_type_offers_video_and_youtube() {
        for (card_type, _) in CARD_TYPES {
            assert_eq!(
                media_fields_for(card_type).video,
                *card_type == "video_to_written",
                "{card_type}"
            );
        }
    }

    #[test]
    fn an_audio_card_offers_no_image_or_video_field() {
        let f = media_fields_for("sound_to_written");
        assert!(f.audio && !f.image && !f.video);
    }

    #[test]
    fn existing_attachments_stay_visible_on_a_type_that_would_hide_them() {
        let f = media_fields_for("sound_to_written").with_existing(true, false, true);
        assert!(f.image && f.audio && f.video);
        // ...and adding nothing changes nothing.
        let unchanged = media_fields_for("sound_to_written").with_existing(false, false, false);
        assert!(unchanged == media_fields_for("sound_to_written"));
    }
}

#[cfg(test)]
mod pure_helper_tests {
    use super::*;

    #[test]
    fn link_type_helpers_agree_with_link_types() {
        for (value, label, directional) in LINK_TYPES {
            assert_eq!(link_type_label(value), *label);
            assert_eq!(link_type_is_directional(value), *directional);
        }
    }

    #[test]
    fn link_type_helpers_handle_an_unknown_value() {
        assert_eq!(link_type_label("no_such_type"), "Unknown");
        assert!(!link_type_is_directional("no_such_type"));
    }
}
