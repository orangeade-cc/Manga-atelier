//! 桌面端与命令行共用的离线工程接口。
mod archive;
pub mod live;
pub mod photo;
pub use archive::{ArchiveReport, archive};
mod assets;
mod storage;
pub use assets::import_image;
pub use storage::{Receipt, Request, Snapshot, Version};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
pub use storage::Project;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Book {
    pub title: String,
    pub pages: Vec<Page>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArtistParams {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cfg_rescale: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variety: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<[u32; 2]>,
    pub model: String,
    pub sampler: String,
    pub steps: u32,
    pub scale: f64,
    pub seed: Option<u32>,
    pub strength: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<ArtistParams>,
    pub name: String,
    pub prompt: String,
    pub negative: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Anchor {
    pub id: String,
    pub center: [f64; 2],
    pub enabled: bool,
    pub role: Recipe,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stroke {
    pub points: Vec<[f64; 2]>,
    pub size: f64,
    pub erase: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Review {
    pub state: ReviewState,
    pub stamp: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewState {
    Passed,
    Rework,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stack: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<Review>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mask: Vec<Stroke>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ink: Vec<Stroke>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub full: Option<Panel>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub whole: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guide: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist: Option<Recipe>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub scene: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub scene_negative: String,
    pub id: String,
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub panels: Vec<Panel>,
    #[serde(default)]
    pub bubbles: Vec<Bubble>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Generation {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cfg_rescale: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variety: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality: Option<bool>,
    pub model: String,
    pub seed: u32,
    pub width: u32,
    pub height: u32,
    pub steps: u32,
    pub scale: f64,
    pub sampler: String,
    pub prompt: String,
    pub negative: String,
    pub local_prompt: String,
    pub local_negative: String,
    pub anchors: Vec<Anchor>,
    pub reference: Option<String>,
    pub strength: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Take {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generation: Option<Generation>,
    pub image: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<[f64; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub framing: Option<[f64; 3]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Panel {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_reference: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generation: Option<Generation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub anchors: Vec<Anchor>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub polygon: Vec<[f64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<Take>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub framing: Option<[f64; 3]>,
    pub id: String,
    /// 工程 assets 目录中的图片文件名。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// 素材中的归一化取景框，不改动原图。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<[f64; 4]>,
    /// 归一化左上角与宽高，坐标原点在画纸左上。
    pub rect: [f64; 4],
    pub prompt: String,
    #[serde(default)]
    pub negative: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lettering {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub underline: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrap: Option<u16>,
    pub size: u16,
    pub horizontal: bool,
    pub shape: Shape,
    pub color: String,
    pub fill: String,
    pub tail: bool,
    pub rotation: i16,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    Oval,
    Soft,
    Rounded,
    Caption,
    Shout,
    Harsh,
    Thought,
    #[serde(rename = "ellipse-mind")]
    EllipseMind,
    Polygon,
    Concentration,
    Strokes,
    #[serde(rename = "double-strokes")]
    DoubleStrokes,

    Box,
    Text,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bubble {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sticker: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ratio: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<Lettering>,
    pub id: String,
    pub text: String,
    pub center: [f64; 2],
    pub tail: [f64; 2],
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Patch {
    pub base_revision: i64,
    pub message: String,
    pub operations: Vec<Operation>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Operation {
    SetMask {
        page_id: String,
        mask: Vec<Stroke>,
        grid: u16,
    },
    ReplacePage {
        page: Page,
    },
    RemovePage {
        page_id: String,
    },
    MovePage {
        page_id: String,
        before: Option<String>,
    },
    InsertPage {
        before: Option<String>,
        page: Page,
    },
    SetPanelArt {
        page_id: String,
        panel_id: String,
        selected: Option<Take>,
        candidates: Vec<Take>,
    },
    SetPageArtist {
        page_id: String,
        artist: Option<Recipe>,
    },
    SetPanelAnchors {
        page_id: String,
        panel_id: String,
        anchors: Vec<Anchor>,
    },
    SetPanelPrompt {
        page_id: String,
        panel_id: String,
        prompt: String,
    },
    SetPanelNegative {
        page_id: String,
        panel_id: String,
        negative: String,
    },
    SetBubbleText {
        page_id: String,
        bubble_id: String,
        text: String,
    },
    MoveBubble {
        page_id: String,
        bubble_id: String,
        center: [f64; 2],
        tail: [f64; 2],
    },
}

fn check_id<'a>(ids: &mut HashSet<&'a str>, id: &'a str, kind: &str) -> Result<()> {
    ensure!(
        !id.trim().is_empty() && id.trim() == id,
        "{kind} ID 不能为空或带有首尾空白"
    );
    ensure!(ids.insert(id), "{kind} ID 重复：{id}");
    Ok(())
}

impl Book {
    pub fn validate(&self) -> Result<()> {
        ensure!(!self.title.trim().is_empty(), "作品名不能为空");
        let mut ids = HashSet::new();
        for page in &self.pages {
            check_id(&mut ids, &page.id, "页面")?;
            ensure!(
                page.width > 0 && page.height > 0,
                "页面 {} 尺寸无效",
                page.id
            );
            ensure!(
                page.grid.is_none_or(|v| (2..=256).contains(&v)),
                "马赛克格宽超出范围"
            );
            if let Some(params) = page.artist.as_ref().and_then(|a| a.params.as_ref()) {
                ensure!(
                    matches!(
                        params.model.as_str(),
                        "nai-diffusion-5-full"
                            | "nai-diffusion-5-full-medium"
                            | "nai-diffusion-5-curated"
                            | "nai-diffusion-4-5-full"
                            | "nai-diffusion-4-5-curated"
                            | "nai-diffusion-4-full"
                            | "nai-diffusion-4-curated-preview"
                    ) && matches!(
                        params.sampler.as_str(),
                        "k_euler_ancestral" | "k_euler" | "k_dpmpp_2m" | "k_dpmpp_2s_ancestral"
                    ) && (1..=50).contains(&params.steps)
                        && (1.0..=10.0).contains(&params.scale)
                        && (0.0..=5.0).contains(&params.strength)
                        && params.cfg_rescale.is_none_or(|v| (0.0..=1.0).contains(&v))
                        && params.resolution.is_none_or(|[w, h]| w > 0 && h > 0),
                    "页面 {} 画师串参数无效",
                    page.id
                );
            }
            for s in page.mask.iter().chain(&page.ink) {
                ensure!(
                    !s.points.is_empty()
                        && (0.5..=4096.).contains(&s.size)
                        && s.points.iter().flatten().all(|n| (0.0..=1.0).contains(n)),
                    "笔迹坐标或笔径无效"
                );
                ensure!(
                    s.color.as_ref().is_none_or(|c| c.len() == 7
                        && c.starts_with('#')
                        && c.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)),
                    "笔迹颜色无效"
                )
            }
            ensure!(
                page.reference.as_ref().is_none_or(|n| valid_asset_name(n)),
                "页级参考文件名无效"
            );
            let mut objects = HashSet::new();
            ensure!(!page.whole || page.full.is_some(), "整页模式缺少整页画稿");
            ensure!(
                page.guide.is_none_or(|v| (0.0..=1.0).contains(&v)),
                "引导强度无效"
            );
            if let Some(f) = &page.full {
                ensure!(f.rect == [0., 0., 1., 1.], "整页稿应覆盖全页");
            }
            for panel in page.panels.iter().chain(page.full.iter()) {
                let mut ids = HashSet::new();
                for anchor in &panel.anchors {
                    check_id(&mut ids, &anchor.id, "格内锚点")?;
                    ensure!(
                        anchor.center.iter().all(|v| (0.0..=1.0).contains(v)),
                        "锚点坐标超出画格"
                    );
                }
                check_id(&mut objects, &panel.id, "页内对象")?;
                ensure!(
                    panel.image.is_some()
                        || (panel.framing.is_none()
                            && panel.crop.is_none()
                            && panel.candidates.is_empty()),
                    "空画格 {} 不能有取景或候选",
                    panel.id
                );
                if let Some(name) = &panel.reference {
                    ensure!(valid_asset_name(name), "精准参考文件名无效")
                }
                ensure!(
                    panel.image.is_some() || panel.generation.is_none(),
                    "空画格不能有生成记录"
                );
                let selected = panel.image.as_ref().map(|image| Take {
                    image: image.clone(),
                    crop: panel.crop,
                    generation: panel.generation.clone(),
                    framing: panel.framing,
                });
                for take in selected.iter().chain(&panel.candidates) {
                    if let Some(g) = &take.generation {
                        ensure!(
                            g.reference
                                .as_ref()
                                .is_none_or(|name| valid_asset_name(name)),
                            "生成记录的参考图无效"
                        );
                    }
                    if let Some([z, x, y]) = take.framing {
                        ensure!(
                            (1.0..=5.0).contains(&z)
                                && (0.0..=1.0).contains(&x)
                                && (0.0..=1.0).contains(&y),
                            "画格 {} 的缩放或偏移无效",
                            panel.id
                        );
                    }
                    let image = &take.image;
                    ensure!(
                        valid_asset_name(image),
                        "画格 {} 的素材文件名无效",
                        panel.id
                    );
                    if let Some([x, y, w, h]) = take.crop {
                        ensure!(
                            panel.image.is_some()
                                && x >= 0.
                                && y >= 0.
                                && w > 0.
                                && h > 0.
                                && x + w <= 1.
                                && y + h <= 1.,
                            "画格 {} 的取景框无效",
                            panel.id
                        );
                    }
                }
                ensure!(
                    panel.polygon.is_empty()
                        || (panel.polygon.len() >= 3
                            && panel
                                .polygon
                                .iter()
                                .flatten()
                                .all(|v| (0.0..=1.0).contains(v))),
                    "画格多边形无效"
                );
                let [x, y, w, h] = panel.rect;
                ensure!(
                    x >= 0.
                        && y >= 0.
                        && w > 0.
                        && h > 0.
                        && x + w <= 1. + 1e-10
                        && y + h <= 1. + 1e-10,
                    "页面 {} 画格 {} 越界或尺寸无效",
                    page.id,
                    panel.id
                );
            }
            for b in &page.bubbles {
                ensure!(
                    b.sticker.as_ref().is_none_or(|n| valid_asset_name(n))
                        && b.ratio.is_none_or(|v| (0.001..=1000.0).contains(&v))
                        && b.opacity.is_none_or(|v| (0.0..=1.0).contains(&v)),
                    "贴图属性无效"
                );
                if let Some(s) = &b.style {
                    ensure!(
                        s.wrap.is_none_or(|n| (1..=200).contains(&n))
                            && s.stroke.as_ref().is_none_or(|c| c.len() == 7
                                && c.starts_with('#')
                                && c.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)),
                        "描边或换行无效"
                    );
                    ensure!(
                        (6..=if b.sticker.is_some() { 16384 } else { 512 }).contains(&s.size)
                            && [&s.color, &s.fill].iter().all(|c| c.len() == 7
                                && c.starts_with('#')
                                && c.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)),
                        "文字字号或颜色无效"
                    );
                }
                check_id(&mut objects, &b.id, "页内对象")?;
                ensure!(
                    b.center
                        .iter()
                        .chain(&b.tail)
                        .all(|v| (0.0..=1.0).contains(v)),
                    "页面 {} 气泡 {} 坐标越界",
                    page.id,
                    b.id
                );
            }
        }
        Ok(())
    }

    fn page_mut(&mut self, id: &str) -> Result<&mut Page> {
        self.pages
            .iter_mut()
            .find(|p| p.id == id)
            .with_context(|| format!("找不到页面 {id}"))
    }

    fn apply(&mut self, op: Operation) -> Result<String> {
        use Operation::*;
        match op {
            SetMask {
                page_id,
                mask,
                grid,
            } => {
                let page = self.page_mut(&page_id)?;
                page.mask = mask;
                page.grid = Some(grid);
                Ok(page_id)
            }
            ReplacePage { page } => {
                let id = page.id.clone();
                *self.page_mut(&id)? = page;
                Ok(id)
            }
            RemovePage { page_id } => {
                self.page_mut(&page_id)?;
                self.pages.retain(|p| p.id != page_id);
                Ok(page_id)
            }
            MovePage { page_id, before } => {
                let i = self
                    .pages
                    .iter()
                    .position(|p| p.id == page_id)
                    .context("页面不存在")?;
                let page = self.pages.remove(i);
                self.apply(InsertPage { page, before })
            }
            InsertPage { before, page } => {
                let pos = match before {
                    Some(id) => self
                        .pages
                        .iter()
                        .position(|p| p.id == id)
                        .with_context(|| format!("找不到插入位置 {id}"))?,
                    None => self.pages.len(),
                };
                let id = page.id.clone();
                self.pages.insert(pos, page);
                Ok(id)
            }
            SetPanelArt {
                page_id,
                panel_id,
                selected,
                candidates,
            } => {
                let p = self.page_mut(&page_id)?.panel_mut(&panel_id)?;
                p.crop = selected.as_ref().and_then(|t| t.crop);
                p.generation = selected.as_ref().and_then(|t| t.generation.clone());
                p.framing = selected.as_ref().and_then(|t| t.framing);
                p.image = selected.map(|t| t.image);
                p.candidates = candidates;
                Ok(page_id)
            }
            SetPageArtist { page_id, artist } => {
                self.page_mut(&page_id)?.artist = artist;
                Ok(page_id)
            }
            SetPanelAnchors {
                page_id,
                panel_id,
                anchors,
            } => {
                self.page_mut(&page_id)?.panel_mut(&panel_id)?.anchors = anchors;
                Ok(page_id)
            }
            SetPanelPrompt {
                page_id,
                panel_id,
                prompt,
            } => {
                self.page_mut(&page_id)?.panel_mut(&panel_id)?.prompt = prompt;
                Ok(page_id)
            }
            SetPanelNegative {
                page_id,
                panel_id,
                negative,
            } => {
                self.page_mut(&page_id)?.panel_mut(&panel_id)?.negative = negative;
                Ok(page_id)
            }
            SetBubbleText {
                page_id,
                bubble_id,
                text,
            } => {
                self.page_mut(&page_id)?.bubble_mut(&bubble_id)?.text = text;
                Ok(page_id)
            }
            MoveBubble {
                page_id,
                bubble_id,
                center,
                tail,
            } => {
                let b = self.page_mut(&page_id)?.bubble_mut(&bubble_id)?;
                b.center = center;
                b.tail = tail;
                Ok(page_id)
            }
        }
    }
}
impl Page {
    fn panel_mut(&mut self, id: &str) -> Result<&mut Panel> {
        self.panels
            .iter_mut()
            .chain(self.full.iter_mut())
            .find(|p| p.id == id)
            .with_context(|| format!("页面 {} 找不到画格 {id}", self.id))
    }
    fn bubble_mut(&mut self, id: &str) -> Result<&mut Bubble> {
        self.bubbles
            .iter_mut()
            .find(|b| b.id == id)
            .with_context(|| format!("页面 {} 找不到气泡 {id}", self.id))
    }
}

pub fn valid_asset_name(name: &str) -> bool {
    !name.contains(['/', '\\', ':', '\0'])
        && !name.starts_with('.')
        && matches!(
            name.to_ascii_lowercase().rsplit('.').next(),
            Some("png" | "jpg" | "jpeg" | "webp")
        )
        && name.contains('.')
}

#[test]
fn artist_parameters_are_optional_and_checked() {
    let mut book: Book = serde_json::from_value(serde_json::json!({
        "title":"Test","pages":[{"id":"p","title":"Page","width":832,"height":1216,
        "panels":[], "bubbles":[], "artist":{"name":"Ink","prompt":"ink","negative":""}}]
    }))
    .unwrap();
    book.validate().unwrap();
    let artist = book.pages[0].artist.as_mut().unwrap();
    assert!(artist.params.is_none());
    artist.params = Some(ArtistParams {
        cfg_rescale: Some(0.25),
        variety: Some(true),
        quality: Some(false),
        resolution: Some([1216, 832]),
        model: "nai-diffusion-4-5-full".into(),
        sampler: "k_euler".into(),
        steps: 24,
        scale: 4.5,
        seed: Some(0),
        strength: 0.6,
    });
    book.validate().unwrap();
    let mut copy: Book = serde_json::from_slice(&serde_json::to_vec(&book).unwrap()).unwrap();
    assert_eq!(book, copy);
    copy.pages[0]
        .artist
        .as_mut()
        .unwrap()
        .params
        .as_mut()
        .unwrap()
        .steps = 0;
    assert!(copy.validate().is_err());
}
