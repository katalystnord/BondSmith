//! The AI copilot: what is asked and answered, and the threads that wait for the answers.
//!
//! `bondsmith-ai` talks to the providers and has the tools. Here the study is handed to it, and what
//! it drew is taken back as one step that can be undone. A chat can take minutes, so the engine does
//! not go along as it does in [`crate::work`]: the copilot gets a copy of the drawing and the spectrum.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use base64::Engine as _;
use bondsmith_ai::{
    AiClient, AiSettings, ChatMessage, ChatResponse, ChatRole, ChemRenderExporter, CliLoginLaunchResult,
    ConnectionTestResult, ContextUsageEstimate, DetectedProvider, HandoffRequest, ImageAttachment, ModelInfo,
    MultimodalChatMessage, ProviderAuthStatus, ProviderKind, SecretString, StreamEvent, ToolContext,
    build_chemistry_handoff_capsule, detect_available_providers, estimate_context_usage,
    format_atom_topology_table, load_settings, save_settings,
};
use bondsmith_engine::EngineCore;
use chem_model::{SceneGraph, StructureWarning};
use egui::Context;
use serde::{Deserialize, Serialize};

use crate::app::{BondSmith, Mode, Picked};
use crate::models;
use crate::prose::Cited;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Assistant,
    Providers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Who {
    User,
    Assistant,
    Error,
}

/// A tool that the copilot used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Used {
    pub name: String,
    pub summary: String,
    /// `None` while it runs.
    pub ok: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Said {
    pub who: Who,
    pub text: String,
    /// What goes to the provider in its place.
    #[serde(default)]
    wire: Option<String>,
    #[serde(default)]
    pub thought: String,
    #[serde(default)]
    pub tools: Vec<Used>,
    #[serde(default)]
    pub badge: String,
    /// The first half of a summary, which only the provider needs.
    #[serde(default)]
    pub hidden: bool,
    /// Who answered.
    #[serde(default)]
    pub from: String,
    /// Why what it drew is not in the drawing.
    #[serde(default)]
    pub note: String,
    /// The drawing after its edit, and how many steps could be undone then.
    #[serde(skip)]
    pub drew: Option<(Box<SceneGraph>, usize)>,
    /// What it drew, when that could not be put in by itself: for which compound.
    #[serde(skip)]
    pub held: Option<(Box<SceneGraph>, String)>,
    #[serde(skip)]
    pub pictures: Vec<Picture>,
}

impl Said {
    fn new(who: Who, text: impl Into<String>) -> Self {
        Self {
            who,
            text: text.into(),
            wire: None,
            thought: String::new(),
            tools: Vec::new(),
            badge: String::new(),
            hidden: false,
            from: String::new(),
            note: String::new(),
            drew: None,
            held: None,
            pictures: Vec::new(),
        }
    }

    fn sent(&self) -> String {
        self.wire.clone().unwrap_or_else(|| self.text.clone())
    }

    fn role(&self) -> ChatRole {
        if self.who == Who::User { ChatRole::User } else { ChatRole::Assistant }
    }
}

/// A picture that goes along with a question.
#[derive(Debug, Clone)]
pub struct Picture {
    pub name: String,
    data: ImageAttachment,
}

impl Picture {
    /// # Errors
    /// It is of a kind that no provider reads, or too large.
    pub fn new(name: impl Into<String>, bytes: &[u8]) -> Result<Self, String> {
        let kind = match bytes {
            [0x89, b'P', b'N', b'G', ..] => "image/png",
            [0xff, 0xd8, 0xff, ..] => "image/jpeg",
            [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
            _ => return Err("Pictures can be PNG, JPEG or WebP.".into()),
        };
        if bytes.len() > bondsmith_ai::MAX_IMAGE_ATTACHMENT_BYTES {
            return Err("The picture is larger than 8 MB.".into());
        }
        let base64_data = base64::engine::general_purpose::STANDARD.encode(bytes);
        Ok(Self { name: name.into(), data: ImageAttachment { mime_type: kind.into(), base64_data } })
    }
}

/// An answer that is being written.
struct Running {
    number: u64,
    /// The study and the compound that it is about, and the drawing as it was.
    file: u32,
    compound: String,
    before: Box<SceneGraph>,
    since: Instant,
    stop: Arc<AtomicBool>,
    doing: String,
}

enum News {
    Event(u64, Box<StreamEvent>),
    Done(u64, Box<Result<ChatResponse, String>>),
    Found(Vec<DetectedProvider>),
    Models(ProviderKind, Vec<ModelInfo>),
    Tested(Box<ConnectionTestResult>),
    Login(Box<Result<CliLoginLaunchResult, String>>),
    /// The sign-in came through, or was not waited for any longer.
    Signed(ProviderKind, Option<Vec<DetectedProvider>>),
}

/// What is typed for a provider and not saved yet.
#[derive(Debug, Clone, Default)]
pub struct Form {
    pub kind: Option<ProviderKind>,
    pub model: String,
    pub custom: String,
    pub url: String,
    pub key: String,
}

pub struct Copilot {
    pub page: Page,
    /// It stands beside the workspace.
    pub beside: bool,
    /// Where the settings are. `None`: they are only kept in memory, and this computer is not
    /// searched for providers.
    pub home: Option<PathBuf>,
    /// The folder that the tools may read and write. `None`: as the desktop program.
    pub folder: Option<PathBuf>,
    pub settings: AiSettings,
    /// The settings could not be read.
    pub trouble: Option<String>,
    awake: bool,
    pub found: Option<Vec<DetectedProvider>>,
    pub looking: bool,
    pub models: Option<(ProviderKind, Vec<ModelInfo>)>,
    pub tested: Option<ConnectionTestResult>,
    pub testing: bool,
    /// A sign-in that is waited for.
    pub signing: Option<(ProviderKind, Option<CliLoginLaunchResult>)>,
    signing_stop: Arc<AtomicBool>,
    /// The chat of each open study.
    chats: BTreeMap<u32, Vec<Said>>,
    /// Chats of studies that are files, by their path.
    kept: BTreeMap<String, Vec<Said>>,
    /// Where the open studies are.
    paths: BTreeMap<u32, String>,
    pub draft: String,
    pub to_draft: bool,
    pub pictures: Vec<Picture>,
    running: Option<Running>,
    /// An answer that waits until the engine is back.
    later: Option<News>,
    /// A question that waits until it is known who can answer.
    asked: Option<String>,
    pub form: Form,
    /// The choice of models is open, at this provider.
    pub switching: Option<ProviderKind>,
    pub banner: bool,
    typed_v: bool,
    number: u64,
    tell: Sender<News>,
    hear: Receiver<News>,
}

impl std::fmt::Debug for Copilot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Copilot")
            .field("page", &self.page)
            .field("chats", &self.chats)
            .finish_non_exhaustive()
    }
}

impl Default for Copilot {
    fn default() -> Self {
        let (tell, hear) = channel();
        Self {
            page: Page::Assistant,
            beside: false,
            home: None,
            folder: None,
            settings: AiSettings::default(),
            trouble: None,
            awake: false,
            found: None,
            looking: false,
            models: None,
            tested: None,
            testing: false,
            signing: None,
            signing_stop: Arc::default(),
            chats: BTreeMap::new(),
            kept: BTreeMap::new(),
            paths: BTreeMap::new(),
            draft: String::new(),
            to_draft: false,
            pictures: Vec::new(),
            running: None,
            later: None,
            asked: None,
            form: Form::default(),
            switching: None,
            banner: false,
            typed_v: false,
            number: 0,
            tell,
            hear,
        }
    }
}

/// It can answer at once.
#[must_use]
pub fn ready(p: &DetectedProvider) -> bool {
    use ProviderAuthStatus as S;
    match p.auth_status {
        S::SignedIn | S::LocalRunning | S::ApiKeyConfigured => true,
        // Not known: trying will tell.
        S::Unknown => p.available,
        S::LocalStopped | S::ApiKeyMissing => p.available && p.mode == "local_server",
        S::SignedOut | S::NotInstalled | S::DesktopOnly => false,
    }
}

const STOPPED: &str = "(stopped)";
/// How much of a chat is kept with its study.
const MOST_KEPT: usize = 40;
const LONGEST_KEPT: usize = 12_000;
const MOST_STUDIES: usize = 50;
/// How much of it goes along with a question.
const MOST_SENT: usize = 12;
pub const MOST_PICTURES: usize = 4;

impl Copilot {
    #[must_use]
    pub fn kind(&self) -> ProviderKind {
        self.settings.active_provider
    }

    #[must_use]
    pub fn of(&self, kind: ProviderKind) -> Option<&DetectedProvider> {
        self.found.as_ref()?.iter().find(|p| p.kind == kind)
    }

    /// Who answers now can, as far as is known.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.found.is_none() || self.of(self.kind()).is_some_and(ready)
    }

    /// For how long an answer is being waited for, and what is being done for it.
    #[must_use]
    pub fn busy(&self) -> Option<(Duration, &str)> {
        self.running.as_ref().map(|r| (r.since.elapsed(), r.doing.as_str()))
    }

    /// The chat of this study is being written to.
    #[must_use]
    pub fn writes_in(&self, file: u32) -> bool {
        self.running.as_ref().is_some_and(|r| r.file == file)
    }

    #[must_use]
    pub fn chat(&self, file: u32) -> &[Said] {
        self.chats.get(&file).map_or(&[], Vec::as_slice)
    }

    #[must_use]
    pub fn usage(&self, file: u32) -> ContextUsageEstimate {
        let (kind, all) = (self.kind(), self.transcript(file));
        estimate_context_usage(kind, models::saved(kind, &self.settings), &all, 0)
    }

    fn transcript(&self, file: u32) -> Vec<ChatMessage> {
        let all = self.chat(file).iter().filter(|s| s.who != Who::Error);
        all.map(|s| ChatMessage { role: s.role(), content: s.sent() }).collect()
    }

    /// Do this beside the window, and tell of it.
    fn beside_window(&self, ctx: &Context, work: impl FnOnce(&dyn Fn(News)) + Send + 'static) {
        let (tell, ctx) = (self.tell.clone(), ctx.clone());
        std::thread::spawn(move || {
            work(&|news| {
                // The window may be gone by then, which is fine.
                let _ = tell.send(news);
                ctx.request_repaint();
            });
        });
    }

    /// Before it is shown the first time: read the settings, and look who can answer.
    pub(crate) fn wake(&mut self, ctx: &Context) {
        if std::mem::replace(&mut self.awake, true) {
            return;
        }
        if let Some(home) = &self.home {
            match load_settings(home) {
                Ok(s) => self.settings = s,
                Err(e) => self.trouble = Some(format!("The settings could not be read: {e}")),
            }
        }
        self.look(ctx);
    }

    /// Look which providers are on this computer.
    pub fn look(&mut self, ctx: &Context) {
        if self.home.is_none() || std::mem::replace(&mut self.looking, true) {
            return;
        }
        let settings = self.settings.clone();
        self.beside_window(ctx, move |tell| {
            tell(News::Found(detect_available_providers(Some(&settings))));
        });
    }

    pub fn list_models(&mut self, ctx: &Context) {
        let settings = self.settings.clone();
        self.beside_window(ctx, move |tell| {
            let all = bondsmith_ai::list_models(&settings).unwrap_or_default();
            tell(News::Models(settings.active_provider, all));
        });
    }

    /// See whether the provider can be reached. This asks no model anything.
    pub fn test(&mut self, ctx: &Context) {
        (self.testing, self.tested) = (true, None);
        let settings = self.settings.clone();
        self.beside_window(ctx, move |tell| {
            tell(News::Tested(Box::new(bondsmith_ai::test_connection(&settings))));
        });
    }

    /// Start the sign-in of a command line program, in the browser.
    pub fn sign_in(&mut self, kind: ProviderKind, ctx: &Context) {
        self.stop_signing();
        self.signing = Some((kind, None));
        let (settings, stop) = (self.settings.clone(), Arc::clone(&self.signing_stop));
        self.beside_window(ctx, move |tell| {
            let result = bondsmith_ai::launch_cli_login(kind, &settings).map_err(|e| e.to_string());
            let wait = result.as_ref().is_ok_and(|r| r.launched || r.already_signed_in);
            tell(News::Login(Box::new(result)));
            if !wait {
                return;
            }
            // A minute and a half, as in the desktop program.
            for _ in 0..36 {
                let found = detect_available_providers(Some(&settings));
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                let signed =
                    found.iter().any(|p| p.kind == kind && p.auth_status == ProviderAuthStatus::SignedIn);
                if signed {
                    tell(News::Signed(kind, Some(found)));
                    return;
                }
                std::thread::sleep(Duration::from_millis(2500));
            }
            if !stop.load(Ordering::Relaxed) {
                tell(News::Signed(kind, None));
            }
        });
    }

    pub fn stop_signing(&mut self) {
        self.signing_stop.store(true, Ordering::Relaxed);
        self.signing_stop = Arc::default();
        self.signing = None;
    }

    /// Change the settings, in the file as it is now: another program may have written to it.
    ///
    /// # Errors
    /// The change is not possible, or the file cannot be read or written. Nothing is changed then.
    pub fn change(&mut self, how: impl FnOnce(&mut AiSettings) -> Result<(), String>) -> Result<(), String> {
        let mut next = match &self.home {
            Some(home) => load_settings(home).map_err(|e| format!("The settings could not be read: {e}"))?,
            None => self.settings.clone(),
        };
        how(&mut next)?;
        if let Some(home) = &self.home {
            save_settings(home, &next).map_err(|e| format!("The settings could not be saved: {e}"))?;
        }
        (self.settings, self.trouble) = (next, None);
        Ok(())
    }

    /// Start filling in the form of this provider with what is saved.
    pub fn fill(&mut self, kind: ProviderKind) {
        let found = self.of(kind).map(|p| p.models.clone()).unwrap_or_default();
        let saved = models::saved(kind, &self.settings).to_owned();
        let all = self.choices(kind);
        let (model, custom) = if saved.is_empty() {
            (models::DEFAULT.to_owned(), String::new())
        } else if kind == ProviderKind::OllamaLocal && !found.is_empty() && !found.contains(&saved) {
            // The one that is set is not installed.
            (found[0].clone(), String::new())
        } else if all.iter().any(|m| m.id == saved) {
            (saved, String::new())
        } else {
            (models::CUSTOM.to_owned(), saved)
        };
        let url = models::url(kind, &self.settings).to_owned();
        self.tested = None;
        self.form = Form { kind: Some(kind), model, custom, url, key: String::new() };
    }

    #[must_use]
    pub fn choices(&self, kind: ProviderKind) -> Vec<models::Model> {
        let live = self.models.as_ref().filter(|m| m.0 == kind).map_or(&[][..], |m| &m.1);
        models::choices(kind, live, self.of(kind).map_or(&[], |p| &p.models))
    }

    /// Save what the form says and use that provider from now on.
    ///
    /// # Errors
    /// As [`Self::change`].
    pub fn save_form(&mut self, forget_key: bool) -> Result<(), String> {
        let form = self.form.clone();
        let Some(kind) = form.kind else { return Ok(()) };
        let model = if form.model == models::CUSTOM { form.custom.trim() } else { form.model.as_str() };
        if model.is_empty() {
            return Err("Type the name of a model, or choose one of the list.".into());
        }
        self.change(|s| {
            models::set(kind, model, s)?;
            let url = form.url.trim();
            let usual = AiSettings::default();
            let or = |usual: String| if url.is_empty() { usual } else { url.to_owned() };
            match kind {
                ProviderKind::OpenAiCompatibleApi => s.openai_base_url = or(usual.openai_base_url),
                ProviderKind::OllamaLocal => s.ollama_base_url = or(usual.ollama_base_url),
                _ => {}
            }
            let key = match kind {
                ProviderKind::AnthropicApi => Some(&mut s.anthropic_api_key),
                ProviderKind::OpenAiCompatibleApi => Some(&mut s.openai_api_key),
                ProviderKind::GeminiApi => Some(&mut s.gemini_api_key),
                _ => None,
            };
            if let Some(key) = key {
                if !form.key.trim().is_empty() {
                    *key = Some(SecretString::new(form.key.trim()));
                } else if forget_key {
                    *key = None;
                }
            }
            s.active_provider = kind;
            Ok(())
        })?;
        self.form.key.clear();
        self.banner = false;
        Ok(())
    }

    /// The key that is saved for this provider, as it may be shown.
    #[must_use]
    pub fn key(&self, kind: ProviderKind) -> Option<String> {
        let s = self.settings.redacted_summary();
        match kind {
            ProviderKind::AnthropicApi => s.anthropic_key_redacted,
            ProviderKind::OpenAiCompatibleApi => s.openai_key_redacted,
            ProviderKind::GeminiApi => s.gemini_key_redacted,
            _ => None,
        }
    }

    fn last(&mut self) -> Option<&mut Said> {
        let file = self.running.as_ref()?.file;
        self.chats.get_mut(&file)?.last_mut()
    }

    /// Stop the answer that is being written. What there is of it stays.
    pub fn stop(&mut self) {
        if let Some(said) = self.last() {
            said.text = format!("{} {STOPPED}", said.text.trim_end()).trim_start().into();
            said.tools.retain(|t| t.ok.is_some());
        }
        if let Some(r) = self.running.take() {
            r.stop.store(true, Ordering::Relaxed);
        }
        self.later = None;
    }

    pub fn clear(&mut self, file: u32) {
        if self.writes_in(file) {
            self.stop();
        }
        self.chats.remove(&file);
    }

    /// Something came in while the answer is written.
    fn event(&mut self, event: StreamEvent) {
        let doing = match &event {
            StreamEvent::Delta { .. } => "Responding...".to_owned(),
            StreamEvent::ThinkingDelta { .. } => "Reasoning...".to_owned(),
            StreamEvent::Status { phase } => phase.replace('\u{2026}', "..."),
            StreamEvent::ToolStart { name } => format!("Running {name}..."),
            StreamEvent::ToolFinish { ok: true, .. } => "Reading what the tool found...".to_owned(),
            StreamEvent::ToolFinish { name, .. } => format!("{name} failed..."),
            // The result says the same, with the drawing.
            StreamEvent::Done { .. } | StreamEvent::Error { .. } => return,
        };
        let Some(said) = self.last() else { return };
        match event {
            StreamEvent::Delta { text } => said.text.push_str(&text),
            StreamEvent::ThinkingDelta { text } => said.thought.push_str(&text),
            StreamEvent::ToolStart { name } => {
                said.tools.push(Used { name, summary: String::new(), ok: None });
            }
            StreamEvent::ToolFinish { name, summary, ok } => {
                let same = said.tools.iter_mut().find(|t| t.name == name && t.ok.is_none());
                if let Some(t) = same {
                    (t.summary, t.ok) = (readable(&summary), Some(ok));
                }
            }
            _ => {}
        }
        if let Some(r) = &mut self.running {
            r.doing = doing;
        }
    }

    /// Chats of studies that are files, to have them again the next time.
    pub(crate) fn to_keep(&self) -> String {
        let mut all = self.kept.clone();
        while all.len() > MOST_STUDIES {
            all.pop_first();
        }
        let open =
            self.paths.iter().filter_map(|(id, path)| Some((path.clone(), shorter(self.chats.get(id)?))));
        all.extend(open);
        serde_json::to_string(&all).unwrap_or_default()
    }

    /// These studies are open. Chats of those that were closed are put away, and of those that were
    /// opened taken out.
    fn follow(&mut self, files: &[bondsmith_engine::backend::StudyFileDto]) {
        let gone: Vec<u32> =
            self.chats.keys().filter(|id| !files.iter().any(|f| f.id == **id)).copied().collect();
        for id in gone {
            if self.writes_in(id) {
                self.stop();
            }
            if let (Some(chat), Some(path)) = (self.chats.remove(&id), self.paths.remove(&id)) {
                self.kept.insert(path, shorter(&chat));
            }
        }
        self.paths = files.iter().filter_map(|f| Some((f.id, f.path.clone()?))).collect();
        for (id, path) in &self.paths {
            if !self.chats.contains_key(id)
                && let Some(chat) = self.kept.remove(path)
            {
                self.chats.insert(*id, chat);
            }
        }
    }

    pub(crate) fn remember(&mut self, text: &str) {
        self.kept = serde_json::from_str(text).unwrap_or_default();
    }
}

/// As much of a chat as is kept.
fn shorter(chat: &[Said]) -> Vec<Said> {
    let all = chat.iter().skip(chat.len().saturating_sub(MOST_KEPT)).filter(|s| !s.text.trim().is_empty());
    all.map(|s| Said { text: cut(&s.text), thought: cut(&s.thought), ..s.clone() }).collect()
}

fn cut(text: &str) -> String {
    match text.char_indices().nth(LONGEST_KEPT) {
        Some((end, _)) => format!("{}...", &text[..end]),
        None => text.to_owned(),
    }
}

/// What a tool says went wrong can be JSON.
fn readable(summary: &str) -> String {
    let t = summary.trim();
    let parsed: Option<serde_json::Value> =
        t.starts_with('{').then(|| serde_json::from_str(t).ok()).flatten();
    let Some(v) = parsed else { return t.to_owned() };
    let word = |k: &str| v.get(k).and_then(|x| x.as_str()).map(str::to_owned);
    match (word("message").or_else(|| word("error")), word("hint")) {
        (Some(m), Some(h)) => format!("{m} ({h})"),
        (Some(m), None) => m,
        _ => t.to_owned(),
    }
}

/// Only the name: where things are on this computer is nobody's business.
fn name_only(path: &str) -> String {
    path.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or("").to_owned()
}

/// What the copilot is told of the study, as the desktop program does it.
fn summary(engine: &EngineCore) -> serde_json::Value {
    let (p, state, report) = (&engine.properties, engine.study_state(""), engine.current_lint_report());
    let mut nmr = engine.bruker_summary();
    if let Some(all) = nmr.as_mut().and_then(|n| n.as_object_mut()) {
        for key in ["folder", "bruker_path"] {
            if let Some(path) = all.get(key).and_then(|v| v.as_str()).map(name_only) {
                all.insert(key.into(), path.into());
            }
        }
    }
    serde_json::json!({
        "source": "bondsmith_desktop",
        "document_name": state.document_name,
        "document_path": state.document_path.as_deref().map(name_only),
        "dirty": state.dirty,
        "compound_id": engine.active_compound_id(),
        "label": p.label,
        "formula": p.formula,
        "smiles": p.smiles,
        "inchi_key": p.inchi_key,
        "style_id": engine.scene.style_id,
        "atoms": engine.scene.atoms.len(),
        "bonds": engine.scene.bonds.len(),
        "arrows": engine.scene.arrows.len(),
        "text_boxes": engine.scene.text_boxes.len(),
        "compounds": state.compounds,
        "compound_count": engine.slots.len(),
        "multiplets_count": engine.multiplets.len(),
        "assignments_count": engine.assignments.len(),
        "nmr_experiment": nmr,
        "warnings": report.warnings,
        "error_count": report.error_count,
        "warning_count": report.warning_count,
        "info_count": report.info_count,
    })
}

/// To look over the structure, or one thing that is wrong with it.
#[must_use]
pub fn review(engine: &EngineCore, only: Option<&StructureWarning>) -> String {
    let p = &engine.properties;
    let or = |s: &str, none: &str| if s.is_empty() { none.to_owned() } else { s.to_owned() };
    let mut text = format!(
        "Review the active BondSmith structure \"{}\":\n- Formula: {}\n- SMILES: {}\n",
        or(&p.label, "Active Compound"),
        or(&p.formula, "(empty)"),
        or(&p.smiles, "(not yet computed)")
    );
    if !p.cip_labels.is_empty() {
        text += &format!("- CIP Stereocenters: {}\n", p.cip_labels.join(", "));
    }
    let line = |w: &StructureWarning| {
        let severity = format!("{:?}", w.severity).to_uppercase();
        let mut t = format!("- [{severity}, {}, {:?}] {}: {}", w.code, w.category, w.title, w.message);
        for (name, ids) in [("atoms", &w.atom_ids), ("bonds", &w.bond_ids)] {
            if !ids.is_empty() {
                t += &format!(" ({name}: {})", ids.join(", "));
            }
        }
        if let Some(hint) = &w.fix_hint {
            t += &format!(" [suggested fix: {hint}]");
        }
        t
    };
    text += &match only {
        Some(w) => format!(
            "\nStructure Check flagged this specific issue:\n{}\n\nPlease explain the chemical issue clearly and recommend (or apply via BondSmith tools) a verified correction.",
            line(w)
        ),
        None if p.warnings.is_empty() => "\nLive Structure Check found 0 valence or stereochemistry warnings. Please perform a deeper scientific sanity check using validate_structure / analyze_molecule: check tautomerism, stereochemical assignments, formal charges, synthetic feasibility, and publication clarity.".into(),
        None => format!(
            "\nStructure Check reported {} diagnostic(s):\n{}\n\nPlease review each warning, explain the underlying chemistry (valence, stereochemistry, or 2D geometry), and recommend or apply verified fixes.",
            p.warnings.len(),
            p.warnings.iter().map(line).collect::<Vec<_>>().join("\n")
        ),
    };
    text
}

/// The atom that is meant by `C4`, `a_4` or `4`: by its number in the drawing, else by its place.
#[must_use]
pub fn atom_of(scene: &SceneGraph, cited: &str) -> Option<chem_model::AtomId> {
    let t = cited.trim();
    if let Some(a) = scene.atoms.iter().find(|a| a.id.to_string() == t) {
        return Some(a.id);
    }
    let start = t.find(|c: char| c.is_ascii_digit())?;
    let digits = t[start..].bytes().take_while(u8::is_ascii_digit).count();
    let n: usize = t[start..start + digits].parse().ok()?;
    let element = t[..start].trim_end_matches(['-', '_', ' ']);
    // `[C4]` is never an oxygen. Hydrogens are mostly not drawn; they stand for what they are on.
    let fits = |a: &&chem_model::SceneAtom| {
        element.is_empty() || element == "a" || element == "H" || a.element.as_str() == element
    };
    let by_number = scene.atoms.iter().find(|a| usize::try_from(a.id.0) == Ok(n));
    by_number.filter(fits).or_else(|| scene.atoms.get(n.checked_sub(1)?).filter(fits)).map(|a| a.id)
}

impl BondSmith {
    /// The number of the study that is active.
    #[must_use]
    pub fn file_id(&self) -> u32 {
        self.files.iter().find(|f| f.active).map_or(0, |f| f.id)
    }

    /// Show the copilot: as a workspace of its own, or beside the one that is open.
    pub fn open_copilot(&mut self, beside: bool) {
        let ctx = self.ctx.clone();
        self.copilot.wake(&ctx);
        self.copilot.to_draft = true;
        if !beside {
            self.go(Mode::Ai);
        } else if !matches!(self.mode, Mode::Ai | Mode::Home) {
            self.copilot.beside = true;
        } else if self.mode == Mode::Home {
            self.go(self.before_home);
            self.copilot.beside = self.mode != Mode::Ai;
        }
    }

    /// Ask this from elsewhere in the window.
    pub fn ask_copilot(&mut self, text: String) {
        self.open_copilot(true);
        self.copilot.page = Page::Assistant;
        if self.copilot.looking {
            // Who can answer is known in a moment.
            self.copilot.asked = Some(text);
            return;
        }
        self.ask_if_ready(text);
    }

    fn ask_if_ready(&mut self, text: String) {
        if self.copilot.is_ready() && self.copilot.busy().is_none() {
            self.send(&text, false);
            return;
        }
        self.copilot.draft = text;
        if !self.copilot.is_ready() {
            self.copilot.banner = true;
            self.copilot.page = Page::Providers;
        }
    }

    /// The study as it is now, for the tools.
    fn context(&mut self) -> Result<ToolContext, String> {
        self.engine.refresh_properties(false);
        let engine = &self.engine;
        let folder = bondsmith_ai::tools::resolve_workspace_root(self.copilot.folder.clone());
        std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        let what = &self.sketch.selection.what;
        let mut ids: Vec<String> = what.atoms.iter().map(ToString::to_string).collect();
        ids.extend(what.bonds.iter().map(ToString::to_string));
        ids.extend(what.arrows.iter().map(ToString::to_string));
        ids.extend(what.texts.iter().map(ToString::to_string));
        ids.extend(what.shapes.iter().map(ToString::to_string));
        ids.extend(what.stamps.iter().map(ToString::to_string));
        let mut all = ToolContext::new()
            .with_scene(engine.scene.clone())
            .with_exporter(Arc::new(ChemRenderExporter::new()))
            .with_workspace_root(folder.clone())
            .with_allowed_export_dir(folder)
            .with_live_selection_ids(ids)
            .with_live_warnings(engine.current_lint_report().warnings);
        if let Ok(json) = serde_json::to_string(&engine.scene) {
            all = all.with_live_scene_json(json);
        }
        if !engine.scene.atoms.is_empty() {
            all = all.with_live_atom_topology(format_atom_topology_table(&engine.scene));
        }
        if let Some(nmr) = engine.live_nmr_snapshot() {
            all = all.with_live_nmr_snapshot(nmr);
        }
        all.active_study_summary = Some(summary(engine));
        Ok(all)
    }

    /// Ask this, with the pictures that are attached if `pictures`.
    pub fn send(&mut self, text: &str, pictures: bool) {
        let ctx = self.ctx.clone();
        let text = text.trim();
        let attached = if pictures { self.copilot.pictures.clone() } else { Vec::new() };
        if (text.is_empty() && attached.is_empty())
            || self.copilot.busy().is_some()
            || self.working().is_some()
        {
            return;
        }
        if let Some(note) = text.strip_prefix("/compact")
            && (note.is_empty() || note.starts_with(char::is_whitespace))
            && attached.is_empty()
        {
            self.copilot.draft.clear();
            let note = Some(note.trim().to_owned()).filter(|n| !n.is_empty());
            self.hand_over(None, note);
            return;
        }
        let mut tools = match self.context() {
            Ok(c) => c,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        let file = self.file_id();
        let wanted = if text.is_empty() {
            "Transcribe this chemistry image into an editable BondSmith structure."
        } else {
            text
        };
        let c = &mut self.copilot;
        let chat = c.chats.entry(file).or_default();
        let mut messages = window(chat);
        let message = |role, content: String, pictures: &[Picture]| {
            let images = pictures.iter().map(|p| p.data.clone()).collect();
            MultimodalChatMessage::with_images(role, content, images)
        };
        messages.push(Said { pictures: attached.clone(), ..Said::new(Who::User, wanted) });
        let messages: Vec<_> = messages.iter().map(|s| message(s.role(), s.sent(), &s.pictures)).collect();
        let shown = if text.is_empty() { "Attached picture" } else { text };
        let wire = text.is_empty().then(|| wanted.to_owned());
        chat.push(Said { wire, pictures: attached, ..Said::new(Who::User, shown) });
        chat.push(Said::new(Who::Assistant, ""));
        if pictures {
            c.draft.clear();
            c.pictures.clear();
        }
        c.number += 1;
        let (number, stop) = (c.number, Arc::new(AtomicBool::new(false)));
        c.running = Some(Running {
            number,
            file,
            compound: self.engine.active_compound_id().to_owned(),
            before: Box::new(self.engine.scene.clone()),
            since: Instant::now(),
            stop: Arc::clone(&stop),
            doing: format!("Thinking ({})...", models::shown(c.kind(), &c.settings)),
        });
        let settings = c.settings.clone();
        let events = c.tell.clone();
        let (repaint, done) = (ctx.clone(), c.tell.clone());
        std::thread::spawn(move || {
            let run = std::panic::AssertUnwindSafe(|| {
                AiClient::new().chat_stream_multimodal(&settings, &messages, &mut tools, stop, |event| {
                    let _ = events.send(News::Event(number, Box::new(event)));
                    repaint.request_repaint();
                })
            });
            let result = std::panic::catch_unwind(run)
                .map_err(|_| "The copilot failed because of an error in the program.".to_owned())
                .and_then(|r| r.map_err(|e| e.to_string()));
            let _ = done.send(News::Done(number, Box::new(result)));
            ctx.request_repaint();
        });
    }

    /// Take in what came from the threads.
    pub(crate) fn hear_copilot(&mut self) {
        let free = self.working().is_none();
        if free {
            self.copilot.follow(&self.files);
        }
        loop {
            let next = self.copilot.later.take().or_else(|| self.copilot.hear.try_recv().ok());
            let Some(news) = next else { return };
            if !free && matches!(news, News::Done(..) | News::Found(_) | News::Signed(..)) {
                self.copilot.later = Some(news);
                return;
            }
            self.take_news(news);
        }
    }

    fn take_news(&mut self, news: News) {
        let c = &mut self.copilot;
        let current = |c: &Copilot, n: u64| c.running.as_ref().is_some_and(|r| r.number == n);
        match news {
            News::Event(n, event) if current(c, n) => c.event(*event),
            News::Done(n, result) if current(c, n) => self.answered(*result),
            // Of an answer that was stopped.
            News::Event(..) | News::Done(..) => {}
            News::Found(all) => {
                (c.found, c.looking) = (Some(all), false);
                if c.page == Page::Providers && c.form.kind.is_none() {
                    c.fill(c.kind());
                }
                if let Some(text) = c.asked.take() {
                    self.ask_if_ready(text);
                }
            }
            News::Models(kind, all) => c.models = Some((kind, all)),
            News::Tested(result) => (c.tested, c.testing) = (Some(*result), false),
            News::Login(result) => match *result {
                Ok(r) if r.launched || r.already_signed_in => {
                    if let Some(s) = &mut c.signing {
                        s.1 = Some(r);
                    }
                }
                Ok(r) => {
                    c.signing = None;
                    self.error = Some(tidy(&r.message));
                }
                Err(e) => {
                    c.signing = None;
                    self.error = Some(e);
                }
            },
            News::Signed(kind, found) => {
                c.signing = None;
                let Some(found) = found else {
                    self.error = Some(format!("No sign-in to {} came through.", models::short(kind)));
                    return;
                };
                c.found = Some(found);
                c.banner = false;
                match c.change(|s| {
                    s.active_provider = kind;
                    Ok(())
                }) {
                    Ok(()) => self.message = format!("Signed in to {}", models::short(kind)),
                    Err(e) => self.error = Some(e),
                }
            }
        }
    }

    /// The answer is there. What it drew goes into the drawing, if that is still as it was.
    fn answered(&mut self, result: Result<ChatResponse, String>) {
        let Some(run) = self.copilot.running.take() else { return };
        let same = self.file_id() == run.file && self.engine.active_compound_id() == run.compound;
        let untouched = same && self.engine.scene == *run.before;
        let (mut drew, mut held, mut note) = (None, None, String::new());
        if let Ok(r) = &result
            && let Some(scene) = r.mutated_scene.as_ref().filter(|s| **s != *run.before)
        {
            if untouched {
                match self.put_in(scene) {
                    Ok(d) => drew = Some(d),
                    Err(e) => note = format!("What it drew was not taken: {e}"),
                }
            } else {
                held = Some((Box::new(scene.clone()), run.compound.clone()));
                note = if same {
                    "You changed the drawing in the meantime, so what the copilot drew is not in it."
                } else {
                    "Another compound is open now, so what the copilot drew is not in the drawing."
                }
                .into();
            }
        }
        let chat = self.copilot.chats.entry(run.file).or_default();
        let Some(said) = chat.last_mut() else { return };
        match result {
            Ok(r) => {
                if !r.text.trim().is_empty() {
                    said.text = r.text;
                } else if said.text.trim().is_empty() {
                    said.text = "(no text in the answer)".into();
                }
                let used = r.tool_calls_made.into_iter();
                said.tools = used
                    .map(|t| Used { name: t.name, summary: readable(&t.summary), ok: Some(t.ok) })
                    .collect();
                said.from = format!("{} \u{b7} {}", r.provider.display_name(), r.model);
                (said.drew, said.held, said.note) = (drew, held, note);
            }
            Err(e) => {
                said.tools.retain(|t| t.ok.is_some());
                if said.text.trim().is_empty() {
                    (said.who, said.text) = (Who::Error, e);
                } else {
                    // What there is of the answer is not thrown away.
                    said.note = e;
                }
            }
        }
    }

    /// Replace the drawing, as one step.
    fn put_in(&mut self, scene: &SceneGraph) -> Result<(Box<SceneGraph>, usize), String> {
        let receipt = self.engine.commit_external_scene(scene.clone(), "AI Assistant edit")?;
        self.engine.refresh_properties(true);
        self.message = receipt.message;
        self.sketch.fresh();
        self.refresh();
        Ok((Box::new(self.engine.scene.clone()), self.engine.undo_stack.len()))
    }

    /// The edit of this answer is the last step, so that Undo takes back just that.
    #[must_use]
    pub fn is_last_step(&self, said: &Said) -> bool {
        said.drew.as_ref().is_some_and(|(scene, steps)| {
            *steps == self.engine.undo_stack.len() && **scene == self.engine.scene
        })
    }

    /// Take back what an answer drew, whatever is on screen.
    pub(crate) fn undo_copilot(&mut self) {
        if let Some(r) = self.act(bondsmith_engine::EngineCore::undo) {
            self.message = r.message;
        }
        self.sketch.fresh();
    }

    /// Put in what an answer drew while the drawing was changed.
    pub fn take_held(&mut self, at: usize) {
        let file = self.file_id();
        let Some((scene, compound)) = self.copilot.chat(file).get(at).and_then(|s| s.held.clone()) else {
            return;
        };
        if compound != self.engine.active_compound_id() || self.working().is_some() {
            return;
        }
        match self.put_in(&scene) {
            Err(e) => self.error = Some(e),
            Ok(drew) => {
                if let Some(s) = self.copilot.chats.get_mut(&file).and_then(|c| c.get_mut(at)) {
                    (s.drew, s.held) = (Some(drew), None);
                    s.note.clear();
                }
            }
        }
    }

    /// Sum up the chat so far, for the same model or for another provider that goes on with it.
    pub fn hand_over(&mut self, to: Option<(ProviderKind, String)>, note: Option<String>) {
        if self.copilot.busy().is_some() {
            return;
        }
        let file = self.file_id();
        let (from, from_model) =
            (self.copilot.kind(), models::saved(self.copilot.kind(), &self.copilot.settings).to_owned());
        let switched = to.is_some();
        let (kind, model) = to.unwrap_or_else(|| (from, from_model.clone()));
        if switched {
            let changed = self.copilot.change(|s| {
                models::set(kind, &model, s)?;
                s.active_provider = kind;
                Ok(())
            });
            if let Err(e) = changed {
                self.error = Some(e);
                return;
            }
            self.copilot.form = Form::default();
            self.copilot.banner = false;
            self.message = format!("{} answers from now on", models::short(kind));
        }
        let messages = self.copilot.transcript(file);
        // Another model of the same provider can read all there is.
        if messages.is_empty() || (switched && kind == from) {
            return;
        }
        let tools = self.context().ok();
        let request = HandoffRequest {
            from_provider: from,
            from_model,
            to_provider: kind,
            to_model: model,
            messages,
            keep_recent_turns: Some(if kind == from { 2 } else { 4 }),
            note,
        };
        let capsule = build_chemistry_handoff_capsule(&request, tools.as_ref());
        let mut all: Vec<Said> = Vec::new();
        for (i, m) in capsule.compacted_messages.iter().enumerate() {
            let who = if m.role == ChatRole::User { Who::User } else { Who::Assistant };
            let mut said = Said::new(who, m.content.clone());
            if i == 0 && m.content.starts_with("[BondSmith Chemistry Handoff Capsule") {
                said.hidden = true;
            } else if i == 1 && all[0].hidden {
                said.wire = Some(m.content.clone());
                said.text = tidy(&capsule.summary_markdown);
                said.badge = if kind == from {
                    format!("Compacted {} turns", capsule.compacted_turn_count)
                } else {
                    format!("Handed from {} to {}", models::short(from), models::short(kind))
                };
                said.from =
                    format!("about {} tokens, before {}", capsule.tokens_after, capsule.tokens_before);
            }
            all.push(said);
        }
        self.copilot.chats.insert(file, all);
    }

    /// Show what an answer cites.
    pub fn show_cited(&mut self, cited: &Cited) {
        match cited {
            Cited::Atom(name) => {
                let Some(id) = atom_of(&self.engine.scene, name) else {
                    self.message = format!("There is no atom {name} in the drawing");
                    return;
                };
                if !matches!(self.mode, Mode::Draw | Mode::Assign) {
                    self.go(Mode::Draw);
                }
                self.sketch.pen = crate::structure::Pen::Move;
                self.sketch.selection.what = Default::default();
                self.sketch.selection.what.atoms.insert(id);
                self.message = format!("Atom {name}");
            }
            Cited::Shift(ppm) => {
                let one = self.spectra.iter().find(|s| s.dimension == "1d").map(|s| s.id.clone());
                if self.one.is_none() || self.two || self.lcms {
                    let Some(id) = one else {
                        self.message = "There is no 1D spectrum".into();
                        return;
                    };
                    self.select(&id);
                }
                if !matches!(self.mode, Mode::Spectra | Mode::Assign) {
                    self.go(Mode::Spectra);
                }
                let proton = self.one.as_ref().is_some_and(|o| o.nucleus == "1H");
                // `zoom_to` leaves some room beside it, to 0.3 and 3 ppm.
                let half = if proton { 0.13 } else { 1.35 };
                self.zoom_to(ppm + half, ppm - half);
                self.message = format!("{ppm:.2} ppm");
            }
            Cited::Pair(text) => {
                let all: Vec<f64> = text
                    .split(|c: char| !(c.is_ascii_digit() || c == '.'))
                    .filter(|t| t.contains('.'))
                    .filter_map(|t| t.parse().ok())
                    .collect();
                let (Some(a), Some(b), true) = (all.first(), all.get(1), self.two) else {
                    self.message = format!("{text}: open that 2D spectrum to see it");
                    return;
                };
                self.go(Mode::Spectra);
                self.mark_view();
                let (f2, f1) = (a.min(*b), a.max(*b));
                self.view2.f2 = crate::scale::Span::new(f2 + 0.6, f2 - 0.6);
                self.view2.f1 = crate::scale::Span::new(f1 + 10.0, f1 - 10.0);
            }
        }
    }

    pub(crate) fn ask_picture(&self) {
        self.ask(&self.ctx, || {
            let dialog = rfd::FileDialog::new().set_title("Attach pictures");
            dialog.add_filter("Pictures", &["png", "jpg", "jpeg", "webp"]).pick_files().map(Picked::Pictures)
        });
    }

    pub(crate) fn attach_files(&mut self, paths: &[PathBuf]) {
        for path in paths {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            match std::fs::read(path) {
                Ok(bytes) => self.attach(&name, &bytes),
                Err(e) => self.error = Some(format!("{}: {e}", path.display())),
            }
        }
    }

    pub fn attach(&mut self, name: &str, bytes: &[u8]) {
        if self.copilot.pictures.len() >= MOST_PICTURES {
            self.error = Some(format!("Up to {MOST_PICTURES} pictures go along with a question."));
            return;
        }
        match Picture::new(name, bytes) {
            Ok(p) => self.copilot.pictures.push(p),
            Err(e) => self.error = Some(e),
        }
    }

    /// A picture can be pasted while the field has the cursor.
    pub(crate) fn paste_picture(&mut self, ctx: &Context) {
        // As for structures: egui tells of Ctrl+V only if there is text. When V comes up that never
        // went down, it was that.
        let mut typed = self.copilot.typed_v;
        let mut paste = false;
        ctx.input(|i| {
            for e in &i.events {
                match e {
                    egui::Event::Paste(_) => typed = true,
                    egui::Event::Key { key: egui::Key::V, pressed, .. } => {
                        paste |= !pressed && !typed;
                        typed = *pressed;
                    }
                    _ => {}
                }
            }
        });
        self.copilot.typed_v = typed;
        if paste && let Some(bytes) = self.clip.picture() {
            self.attach("Pasted picture", &bytes);
        }
    }
}

/// What goes along of the chat so far: the last messages, and before them a summary if there is one.
fn window(chat: &[Said]) -> Vec<Said> {
    let clean: Vec<&Said> = chat
        .iter()
        .enumerate()
        .filter(|(i, s)| {
            let failed = s.who == Who::User && chat.get(i + 1).is_some_and(|n| n.who == Who::Error);
            s.who != Who::Error && !failed && !s.sent().trim().is_empty()
        })
        .map(|(_, s)| s)
        .collect();
    let start = clean.len().saturating_sub(MOST_SENT);
    let mut all: Vec<Said> = Vec::new();
    let lead = clean.iter().rposition(|s| s.hidden).filter(|i| *i < start);
    if let Some(i) = lead {
        all.extend(clean[i..(i + 2).min(start)].iter().map(|s| (*s).clone()));
    }
    // It begins with a question.
    all.extend(clean[start..].iter().skip_while(|s| s.who != Who::User).map(|s| (*s).clone()));
    all
}

/// Text of the crates below, without the long dashes that this window does not use.
#[must_use]
pub fn tidy(text: &str) -> String {
    text.replace(" \u{2014} ", ": ").replace(['\u{2013}', '\u{2014}'], "-").replace('\u{2026}', "...")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_messages_go_along_and_failures_do_not() {
        let mut chat = vec![Said::new(Who::User, "lost"), Said::new(Who::Error, "no answer")];
        for i in 0..10 {
            chat.push(Said::new(Who::User, format!("q{i}")));
            chat.push(Said::new(Who::Assistant, format!("a{i}")));
        }
        let sent: Vec<_> = window(&chat).iter().map(Said::sent).collect();
        assert_eq!((sent.len(), sent[0].as_str(), sent[11].as_str()), (12, "q4", "a9"));

        // A summary stays in front.
        chat.insert(0, Said { hidden: true, ..Said::new(Who::User, "capsule") });
        chat.insert(1, Said { wire: Some("received".into()), ..Said::new(Who::Assistant, "for people") });
        let sent: Vec<_> = window(&chat).iter().map(Said::sent).collect();
        assert_eq!(
            (sent.len(), sent[0].as_str(), sent[1].as_str(), sent[2].as_str()),
            (14, "capsule", "received", "q4")
        );
    }

    #[test]
    fn an_atom_is_found_by_its_number_or_its_place() {
        let scene = chem_model::naming::scene_from_smiles("CCO", "acs_1996", 14.4).unwrap().scene;
        let ids: Vec<_> = scene.atoms.iter().map(|a| a.id).collect();
        assert_eq!(atom_of(&scene, &ids[1].to_string()), Some(ids[1]));
        let o = ids[2];
        assert_eq!(atom_of(&scene, &format!("O{}", o.0)), Some(o));
        assert_eq!(atom_of(&scene, &format!("N{}", o.0)), None);
        assert_eq!(atom_of(&scene, "C99"), None);
    }

    #[test]
    fn pictures_are_known_by_what_is_in_them() {
        assert!(Picture::new("a", b"\x89PNG\r\n\x1a\n").is_ok());
        assert!(Picture::new("a.png", b"GIF89a").is_err());
    }
}
