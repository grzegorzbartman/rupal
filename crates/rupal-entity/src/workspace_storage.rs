//! The `workspace` content entity storage:
//! `SqlContentEntityStorage` of an entity type with a string ID, which the
//! integer-ID storage of rupal-entity does not handle. Two tables:
//! `workspace` (base) and `workspace_revision`; the entity type is neither
//! translatable nor bundled, so `workspace_field_data` and
//! `workspace_field_revision` are never created.
//!
//! `WorkspaceRepository::loadTree()` is [`load_tree`].

use crate::sql::SqlStorageError;
use crate::workspaces::ActiveWorkspace;
use rupal_database::{Args, Connection, Value as DbValue};

/// A workspace entity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    /// `id`.
    pub id: String,
    /// `revision_id` (`None`: new).
    pub revision_id: Option<i64>,
    /// `uuid`.
    pub uuid: String,
    /// `uid` (the owner).
    pub uid: i64,
    /// `label`.
    pub label: String,
    /// `parent`.
    pub parent: Option<String>,
    /// `provider` (`default`).
    pub provider: String,
    /// `changed`.
    pub changed: i64,
    /// `created`.
    pub created: i64,
}

impl Workspace {
    /// `Workspace::create()`: a new workspace with the default provider.
    #[must_use]
    pub fn create(id: &str, label: &str, uid: i64, uuid: String, now: i64) -> Self {
        Self {
            id: id.to_owned(),
            revision_id: None,
            uuid,
            uid,
            label: label.to_owned(),
            parent: None,
            provider: "default".into(),
            changed: now,
            created: now,
        }
    }

    /// `hasParent()`.
    #[must_use]
    pub fn has_parent(&self) -> bool {
        self.parent.is_some()
    }

    /// The workspace as the active workspace of a request.
    #[must_use]
    pub fn active(&self) -> ActiveWorkspace {
        ActiveWorkspace {
            id: self.id.clone(),
            label: self.label.clone(),
            owner: self.uid,
            parent: self.parent.clone(),
        }
    }
}

fn text(v: Option<&DbValue>) -> String {
    match v {
        Some(DbValue::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
        Some(v) => v.to_php_string().unwrap_or_default(),
        None => String::new(),
    }
}

fn int(v: Option<&DbValue>) -> i64 {
    v.and_then(|v| v.to_php_string())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

fn from_row(r: &rupal_database::Row) -> Workspace {
    let parent = text(r.get("parent"));
    Workspace {
        id: text(r.get("id")),
        revision_id: Some(int(r.get("revision_id"))),
        uuid: text(r.get("uuid")),
        uid: int(r.get("uid")),
        label: text(r.get("label")),
        parent: (!parent.is_empty()).then_some(parent),
        provider: text(r.get("provider")),
        changed: int(r.get("changed")),
        created: int(r.get("created")),
    }
}

/// `Workspace::load($id)`.
///
/// # Errors
///
/// A database error.
pub async fn load(conn: &Connection, id: &str) -> Result<Option<Workspace>, SqlStorageError> {
    let rows = conn
        .fetch_all(
            "SELECT * FROM {workspace} WHERE id = :id",
            &rupal_database::args![":id" => id],
        )
        .await?;
    Ok(rows.first().map(from_row))
}

/// `loadMultiple()`: every workspace, in ID order (the storage's SQL order).
///
/// # Errors
///
/// A database error.
pub async fn load_multiple(conn: &Connection) -> Result<Vec<Workspace>, SqlStorageError> {
    let rows = conn
        .fetch_all("SELECT * FROM {workspace} ORDER BY id", &Args::new())
        .await?;
    Ok(rows.iter().map(from_row).collect())
}

/// `save()` with a new revision (`WorkspaceForm::save()` sets
/// `setNewRevision(TRUE)`): the base row and a revision row, then
/// `postSave()` (a new child workspace copies its parent's associations).
/// Returns `true` for a new workspace (`SAVED_NEW`).
///
/// # Errors
///
/// A database error.
pub async fn save(
    conn: &Connection,
    workspace: &mut Workspace,
    request_time: i64,
) -> Result<bool, SqlStorageError> {
    save_revision(conn, workspace, request_time, true).await
}

/// `save()` of an existing or new workspace: `new_revision` is
/// `setNewRevision()` (an API save of a loaded workspace writes its current
/// revision row in place, like `SqlContentEntityStorage`; a new workspace
/// always gets its first revision). Returns `true` for a new workspace.
///
/// # Errors
///
/// A database error.
pub async fn save_revision(
    conn: &Connection,
    workspace: &mut Workspace,
    request_time: i64,
    new_revision: bool,
) -> Result<bool, SqlStorageError> {
    let is_new = workspace.revision_id.is_none();
    workspace.changed = request_time;
    let tx = conn.start_transaction(None).await?;
    let result = async {
        if is_new {
            conn.query(
                "INSERT INTO {workspace} (id, revision_id, uuid, uid, label, parent, provider, changed, created) VALUES (:id, NULL, :uuid, :uid, :label, :parent, :provider, :changed, :created)",
                &rupal_database::args![
                    ":id" => workspace.id.as_str(),
                    ":uuid" => workspace.uuid.as_str(),
                    ":uid" => workspace.uid,
                    ":label" => workspace.label.as_str(),
                    ":parent" => workspace.parent.clone().map_or(DbValue::Null, DbValue::Str),
                    ":provider" => workspace.provider.as_str(),
                    ":changed" => workspace.changed,
                    ":created" => workspace.created,
                ],
            )
            .await?;
        }
        let revision_id = match workspace.revision_id {
            Some(rev) if !new_revision => {
                conn.query(
                    "UPDATE {workspace_revision} SET label = :label, changed = :changed WHERE revision_id = :rev",
                    &rupal_database::args![
                        ":label" => workspace.label.as_str(),
                        ":changed" => workspace.changed,
                        ":rev" => rev,
                    ],
                )
                .await?;
                rev
            }
            _ => conn
            .query(
                "INSERT INTO {workspace_revision} (id, label, changed, revision_default) VALUES (:id, :label, :changed, 1)",
                &rupal_database::args![
                    ":id" => workspace.id.as_str(),
                    ":label" => workspace.label.as_str(),
                    ":changed" => workspace.changed,
                ],
            )
            .await?
            .last_insert_id
            .ok_or_else(|| SqlStorageError::Config("workspace: no revision ID".into()))?,
        };
        conn.query(
            "UPDATE {workspace} SET revision_id = :rev, uid = :uid, label = :label, changed = :changed WHERE id = :id",
            &rupal_database::args![
                ":rev" => revision_id,
                ":uid" => workspace.uid,
                ":label" => workspace.label.as_str(),
                ":changed" => workspace.changed,
                ":id" => workspace.id.as_str(),
            ],
        )
        .await?;
        workspace.revision_id = Some(revision_id);
        if is_new && let Some(parent) = &workspace.parent {
            crate::workspaces::initialize_workspace(conn, &workspace.id, parent).await?;
        }
        Ok::<(), SqlStorageError>(())
    }
    .await;
    match result {
        Ok(()) => tx.commit(conn).await?,
        Err(e) => {
            tx.rollback(conn).await?;
            return Err(e);
        }
    }
    let tags = vec![
        "workspace_list".to_owned(),
        format!("workspace:{}", workspace.id),
    ];
    rupal_cache::invalidate_tags_now(conn, &tags)
        .await
        .map_err(|e| SqlStorageError::Config(format!("cache tags: {e}")))?;
    Ok(is_new)
}

/// One entry of `WorkspaceRepository::loadTree()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeEntry {
    /// The workspace.
    pub workspace: Workspace,
    /// `depth`.
    pub depth: usize,
    /// `ancestors` (nearest first).
    pub ancestors: Vec<String>,
    /// `descendants`.
    pub descendants: Vec<String>,
}

/// `strnatcasecmp()` of two labels: case-insensitive, digit runs compare
/// as numbers.
fn natcase(a: &str, b: &str) -> std::cmp::Ordering {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let mut n = String::new();
                while let Some(c) = x.peek().copied().filter(char::is_ascii_digit) {
                    n.push(c);
                    x.next();
                }
                let mut m = String::new();
                while let Some(d) = y.peek().copied().filter(char::is_ascii_digit) {
                    m.push(d);
                    y.next();
                }
                let (n, m) = (n.trim_start_matches('0'), m.trim_start_matches('0'));
                let o = n.len().cmp(&m.len()).then_with(|| n.cmp(m));
                if o != std::cmp::Ordering::Equal {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                if c != d {
                    return c.cmp(&d);
                }
                x.next();
                y.next();
            }
        }
    }
}

/// `WorkspaceProviderBase::checkAccess()` (`WorkspaceAccessControlHandler`):
/// `operation` is `view`, `update`, `delete`, `publish` or `view all
/// revisions`. Returns `Err(reason)` for a forbidden result (a child
/// workspace cannot be published), `Ok(allowed)` otherwise.
///
/// # Errors
///
/// The forbidden reason.
pub fn check_access(
    workspace: &Workspace,
    operation: &str,
    uid: i64,
    has_permission: &dyn Fn(&str) -> bool,
) -> Result<bool, String> {
    if operation == "publish" && workspace.has_parent() {
        return Err("Only top-level workspaces can be published.".into());
    }
    if has_permission("administer workspaces") {
        return Ok(true);
    }
    let op = match operation {
        "update" | "publish" => "edit",
        "view all revisions" => "view",
        o => o,
    };
    if has_permission(&format!("{op} any workspace")) {
        return Ok(true);
    }
    Ok(uid != 0 && uid == workspace.uid && has_permission(&format!("{op} own workspace")))
}

/// `QueryParameterWorkspaceNegotiator::getQueryToken()`: the first 8
/// characters of `Crypt::hmacBase64($workspace_id, $hash_salt)`.
#[must_use]
pub fn query_token(workspace_id: &str, hash_salt: &str) -> String {
    rupal_component::crypt::hmac_base64(workspace_id.as_bytes(), hash_salt.as_bytes())
        .chars()
        .take(8)
        .collect()
}

/// `WorkspaceRepository::loadTree()`: the workspaces in tree order
/// (children after their parent, siblings by natural label order).
///
/// # Errors
///
/// A database error.
pub async fn load_tree(conn: &Connection) -> Result<Vec<TreeEntry>, SqlStorageError> {
    let mut all = load_multiple(conn).await?;
    all.sort_by(|a, b| natcase(&a.label, &b.label));
    fn walk(
        all: &[Workspace],
        parent: Option<&str>,
        ancestors: &[String],
        out: &mut Vec<TreeEntry>,
    ) {
        for w in all.iter().filter(|w| w.parent.as_deref() == parent) {
            let index = out.len();
            out.push(TreeEntry {
                workspace: w.clone(),
                depth: ancestors.len(),
                ancestors: ancestors.iter().rev().cloned().collect(),
                descendants: Vec::new(),
            });
            let mut next = ancestors.to_vec();
            next.push(w.id.clone());
            walk(all, Some(&w.id), &next, out);
            let descendants: Vec<String> = out[index + 1..]
                .iter()
                .map(|e| e.workspace.id.clone())
                .collect();
            out[index].descendants = descendants;
        }
    }
    let mut out = Vec::new();
    walk(&all, None, &[], &mut out);
    Ok(out)
}
