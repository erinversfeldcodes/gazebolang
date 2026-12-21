use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A tree node with no content — what the sidebar renders. `parent_id` is
/// `None` for a root-level page (the tree can have more than one root).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageTreeNode {
    pub id: Uuid,
    pub parent_id: Option<Uuid>,
    pub slug: String,
    pub title: String,
    pub position: i32,
}

/// A page's current content — `content_json` is the canonical `BlockNote`
/// document (what the editor loads), `content_markdown` is a derived export
/// (what a read-only, signed-out view renders, and what search/diffing use).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageContent {
    pub id: Uuid,
    pub parent_id: Option<Uuid>,
    pub slug: String,
    pub title: String,
    pub content_json: String,
    pub content_markdown: String,
    /// `content_json` rendered to HTML server-side (via
    /// `render_blocks_html`, then `with_table_of_contents`, then
    /// `with_footnotes`) — what the read-only view injects with
    /// `inner_html`, so a plain visitor never has to load the editor's JS
    /// just to read a page. Already includes a "Contents" box if the page
    /// has one (inserted via the editor's Insert menu, or added
    /// automatically for a page with 2+ headings and no explicit
    /// placement) and a generated "Footnotes" list at the end if the page
    /// has any — nothing further to render for either.
    pub content_html: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TocEntry {
    pub level: u8,
    pub id: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageSearchResult {
    pub id: Uuid,
    pub slug: String,
    pub title: String,
    /// Already has the matched terms wrapped in `<b>...</b>` (from
    /// Postgres's `ts_headline`) — render with `inner_html`, not as plain
    /// text, or the highlighting is just literal angle brackets on screen.
    pub snippet: String,
}

/// A card that cites this page — just enough for a backlink list
/// (`EditCardPage` is the only place a card's own detail lives).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinkedCard {
    pub id: Uuid,
    pub target_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageRevisionSummary {
    pub id: Uuid,
    pub author_id: Uuid,
    pub title: String,
    /// RFC3339, formatted server-side — `OffsetDateTime` itself has no
    /// precedent for crossing the wire anywhere else in this codebase, so
    /// this keeps the client-facing type unambiguous rather than leaning
    /// on `time`'s serde impl doing the right thing by default.
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RevisionDiff {
    pub current_title: String,
    /// Line-level diff against the revision immediately before this one
    /// (or against an empty page, for a first revision), rendered to HTML
    /// server-side with changed lines wrapped in `<ins>`/`<del>` — render
    /// with `inner_html`, matching `PageContent::content_html`.
    pub diff_html: String,
}

#[cfg(feature = "ssr")]
async fn require_user() -> Result<crate::auth::UserRow, ServerFnError> {
    let state = expect_context::<crate::state::AppState>();
    let cookies = leptos_axum::extract::<tower_cookies::Cookies>()
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    crate::auth::require_user(&state.db_pool, &cookies)
        .await
        .map_err(ServerFnError::new)
}

/// Lowercase letters/digits only, runs separated by a single hyphen — a
/// cosmetic URL suffix, not the lookup key (routing is always by page id),
/// so this never needs to be unique: two siblings can end up with the same
/// slug and nothing breaks, it's just a less distinctive link to look at.
#[cfg(feature = "ssr")]
fn slugify(title: &str) -> String {
    let mut slug = String::with_capacity(title.len());
    let mut last_was_hyphen = true; // avoids a leading hyphen
    for ch in title.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            last_was_hyphen = false;
        } else if !last_was_hyphen {
            slug.push('-');
            last_was_hyphen = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.is_empty() {
        slug.push_str("page");
    }
    slug
}

// Browsing the tree and reading a page is public, same as cards/decks —
// only create/edit/move/delete require a signed-in user.

#[server]
pub async fn list_page_tree() -> Result<Vec<PageTreeNode>, ServerFnError> {
    let state = expect_context::<crate::state::AppState>();
    let rows = crate::db::list_page_tree(&state.db_pool)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(rows
        .into_iter()
        .map(|r| PageTreeNode {
            id: r.id,
            parent_id: r.parent_id,
            slug: r.slug,
            title: r.title,
            position: r.position,
        })
        .collect())
}

#[server]
pub async fn search_pages(query: String) -> Result<Vec<PageSearchResult>, ServerFnError> {
    let state = expect_context::<crate::state::AppState>();
    let rows = crate::db::search_pages(&state.db_pool, &query)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(rows
        .into_iter()
        .map(|r| PageSearchResult {
            id: r.id,
            slug: r.slug,
            title: r.title,
            snippet: r.snippet,
        })
        .collect())
}

#[server]
pub async fn get_page(page_id: Uuid) -> Result<Option<PageContent>, ServerFnError> {
    let state = expect_context::<crate::state::AppState>();
    let row = crate::db::get_page(&state.db_pool, page_id)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(row.map(|r| {
        let content_html = render_blocks_html(&r.content_json);
        let toc = extract_toc(&content_html);
        let content_html = with_table_of_contents(content_html, &toc);
        let content_html = with_footnotes(content_html);
        PageContent {
            id: r.id,
            parent_id: r.parent_id,
            slug: r.slug,
            title: r.title,
            content_json: r.content_json,
            content_markdown: r.content_markdown,
            content_html,
        }
    }))
}

#[server]
pub async fn create_page(parent_id: Option<Uuid>, title: String) -> Result<Uuid, ServerFnError> {
    let user = require_user().await?;
    let state = expect_context::<crate::state::AppState>();
    let slug = slugify(&title);
    crate::db::create_page(&state.db_pool, user.id, parent_id, &title, &slug)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))
}

#[server]
pub async fn save_page_revision(
    page_id: Uuid,
    title: String,
    content_json: String,
    content_markdown: String,
) -> Result<Uuid, ServerFnError> {
    let user = require_user().await?;
    let state = expect_context::<crate::state::AppState>();
    crate::db::save_page_revision(
        &state.db_pool,
        page_id,
        user.id,
        &title,
        &content_json,
        &content_markdown,
    )
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))
}

#[server]
pub async fn rename_page(page_id: Uuid, title: String) -> Result<(), ServerFnError> {
    require_user().await?;
    let state = expect_context::<crate::state::AppState>();
    let slug = slugify(&title);
    crate::db::rename_page(&state.db_pool, page_id, &title, &slug)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))
}

/// Reparents to the end of the new parent's children — not an arbitrary
/// drag-to-position reorder (no UI for that yet), so the position is
/// always computed server-side rather than trusted from the client. Cycle
/// prevention (moving a page into its own subtree) is the caller's job:
/// the "Move" picker in app.rs excludes the page itself and its
/// descendants from the choices it offers, rather than this function
/// re-deriving the same tree walk the client already did to build that
/// list.
#[server]
pub async fn move_page(page_id: Uuid, new_parent_id: Option<Uuid>) -> Result<(), ServerFnError> {
    require_user().await?;
    let state = expect_context::<crate::state::AppState>();
    crate::db::move_page_to_end(&state.db_pool, page_id, new_parent_id)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))
}

/// Drag-to-reorder among the page's own current siblings — `relative_to`
/// is the id of another sibling it was dropped on, not a raw index: an
/// index would need the client to account for the list shifting once the
/// dragged page is pulled out of it, which `db::reorder_page` already
/// does server-side by re-deriving the sibling order from the database
/// rather than trusting a client-computed number. Reparenting (dragging
/// onto a page with a *different* parent) isn't handled here — that's
/// still the "Move" picker's job, same as before this existed.
#[server]
pub async fn reorder_page(
    page_id: Uuid,
    relative_to: Uuid,
    insert_after: bool,
) -> Result<(), ServerFnError> {
    require_user().await?;
    let state = expect_context::<crate::state::AppState>();
    crate::db::reorder_page(&state.db_pool, page_id, relative_to, insert_after)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))
}

#[server]
pub async fn delete_page(page_id: Uuid) -> Result<(), ServerFnError> {
    require_user().await?;
    let state = expect_context::<crate::state::AppState>();
    let has_children = crate::db::page_has_children(&state.db_pool, page_id)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    if has_children {
        return Err(ServerFnError::new(
            "move or delete this page's children first",
        ));
    }
    crate::db::delete_page(&state.db_pool, page_id)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))
}

#[server]
pub async fn list_page_revisions(page_id: Uuid) -> Result<Vec<PageRevisionSummary>, ServerFnError> {
    let state = expect_context::<crate::state::AppState>();
    let rows = crate::db::list_page_revisions(&state.db_pool, page_id)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    rows.into_iter()
        .map(|r| {
            let created_at = r
                .created_at
                .format(&time::format_description::well_known::Rfc3339)
                .map_err(|e| ServerFnError::new(e.to_string()))?;
            Ok(PageRevisionSummary {
                id: r.id,
                author_id: r.author_id,
                title: r.title,
                created_at,
            })
        })
        .collect()
}

/// Diffs `revision_id` against the revision immediately before it (a
/// GitHub-commit-style "what changed here", not an arbitrary A/B compare —
/// see the wiki planning notes for why that's the deliberate starting scope).
#[server]
pub async fn get_revision_diff(
    page_id: Uuid,
    revision_id: Uuid,
) -> Result<RevisionDiff, ServerFnError> {
    let state = expect_context::<crate::state::AppState>();
    let revision = crate::db::get_revision(&state.db_pool, revision_id)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?
        .ok_or_else(|| ServerFnError::new("revision not found"))?;
    let previous_markdown =
        crate::db::previous_revision_markdown(&state.db_pool, page_id, revision_id)
            .await
            .map_err(|e| ServerFnError::new(e.to_string()))?;
    let diff_html = render_diff_html(
        previous_markdown.as_deref().unwrap_or(""),
        &revision.content_markdown,
    );
    Ok(RevisionDiff {
        current_title: revision.title,
        diff_html,
    })
}

/// Attaches a grammar page to a card — the card side of the link
/// (`add_card_to_deck`'s counterpart) dispatches `RemovePageFromCard` the
/// same way, from `EditCardPage`'s "Grammar pages" checkbox list.
#[server]
pub async fn add_page_to_card(card_id: Uuid, page_id: Uuid) -> Result<(), ServerFnError> {
    require_user().await?;
    let state = expect_context::<crate::state::AppState>();
    crate::db::add_page_to_card(&state.db_pool, card_id, page_id)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))
}

#[server]
pub async fn remove_page_from_card(card_id: Uuid, page_id: Uuid) -> Result<(), ServerFnError> {
    require_user().await?;
    let state = expect_context::<crate::state::AppState>();
    crate::db::remove_page_from_card(&state.db_pool, card_id, page_id)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))
}

/// The cards that link to `page_id` — rendered as a backlink list on the
/// page itself, so the connection a card makes to this page is visible
/// from both sides, not just from the card's edit form.
#[server]
pub async fn cards_for_page(page_id: Uuid) -> Result<Vec<LinkedCard>, ServerFnError> {
    let state = expect_context::<crate::state::AppState>();
    let rows = crate::db::cards_for_page(&state.db_pool, page_id)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(rows
        .into_iter()
        .map(|r| LinkedCard {
            id: r.id,
            target_text: r.target_text,
        })
        .collect())
}

#[cfg(feature = "ssr")]
pub(super) fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// `escape_html` plus the one character that matters for a double-quoted
/// attribute value specifically — a bare `escape_html` would let a `"` in,
/// say, an image's alt text or a link's `href` close the attribute early
/// and inject whatever follows as new markup/attributes.
#[cfg(feature = "ssr")]
pub(super) fn escape_attr(s: &str) -> String {
    escape_html(s).replace('"', "&quot;")
}

/// Line-level diff, not word-level: markdown source is already closer to
/// prose-per-line than code, and a line granularity is both cheaper to
/// compute and plainer to read than `similar`'s finer-grained options here.
#[cfg(feature = "ssr")]
fn render_diff_html(old: &str, new: &str) -> String {
    use similar::{ChangeTag, TextDiff};
    let diff = TextDiff::from_lines(old, new);
    let mut html = String::new();
    for change in diff.iter_all_changes() {
        let escaped = escape_html(&change.to_string());
        match change.tag() {
            ChangeTag::Delete => {
                html.push_str("<del>");
                html.push_str(&escaped);
                html.push_str("</del>");
            }
            ChangeTag::Insert => {
                html.push_str("<ins>");
                html.push_str(&escaped);
                html.push_str("</ins>");
            }
            ChangeTag::Equal => html.push_str(&escaped),
        }
    }
    html
}

/// Never rewrites history — restoring an old revision creates a *new* one
/// with that old content, same append-only shape as everything else here.
#[server]
pub async fn restore_revision(page_id: Uuid, revision_id: Uuid) -> Result<Uuid, ServerFnError> {
    let user = require_user().await?;
    let state = expect_context::<crate::state::AppState>();
    let revision = crate::db::get_revision(&state.db_pool, revision_id)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?
        .ok_or_else(|| ServerFnError::new("revision not found"))?;
    crate::db::save_page_revision(
        &state.db_pool,
        page_id,
        user.id,
        &revision.title,
        &revision.content_json,
        &revision.content_markdown,
    )
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))
}

#[cfg(feature = "ssr")]
mod render;
#[cfg(feature = "ssr")]
use render::{extract_toc, render_blocks_html, with_footnotes, with_table_of_contents};
