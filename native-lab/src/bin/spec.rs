//! Native equivalent of ui/src/generation.ts. Bucket data from ui/src/buckets.mjs.
use base64::{Engine, engine::general_purpose::STANDARD};
use manga_core::{Anchor, ArtistParams, Generation, Page, Panel, Recipe};
use serde_json::{Value, json};
use std::path::Path;
pub const MODELS: [(&str, &str); 7] = [
    ("V5 High", "nai-diffusion-5-full"),
    ("V5 Medium", "nai-diffusion-5-full-medium"),
    ("V5 Curated", "nai-diffusion-5-curated"),
    ("V4.5 Full", "nai-diffusion-4-5-full"),
    ("V4.5 Curated", "nai-diffusion-4-5-curated"),
    ("V4 Full", "nai-diffusion-4-full"),
    ("V4 Curated", "nai-diffusion-4-curated-preview"),
];
pub fn defaults() -> ArtistParams {
    ArtistParams {
        model: MODELS[0].1.into(),
        steps: 28,
        scale: 5.,
        strength: 0.6,
        sampler: "k_euler_ancestral".into(),
        quality: None,
        seed: None,
        cfg_rescale: None,
        variety: None,
        resolution: None,
    }
}
pub fn recipe() -> Recipe {
    Recipe {
        name: "未命名".into(),
        params: None,
        prompt: String::new(),
        negative: String::new(),
    }
}
fn bucket(w: f64, h: f64) -> [u32; 2] {
    static LIST: std::sync::OnceLock<Vec<[u32; 2]>> = std::sync::OnceLock::new();
    let r = (w.max(1.) / h.max(1.)).ln();
    let d = |b: &[u32; 2]| (r - (b[0] as f64 / b[1] as f64).ln()).abs();
    *LIST
        .get_or_init(|| serde_json::from_str(include_str!("buckets.json")).unwrap())
        .iter()
        .min_by(|a, b| d(a).total_cmp(&d(b)))
        .unwrap()
}
fn join(parts: &[&str]) -> String {
    parts
        .iter()
        .map(|v| v.trim())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}
pub fn build(p: &Page, f: &Panel) -> Result<Generation, String> {
    let mut g = preview(p, f)?;
    if p.artist
        .as_ref()
        .and_then(|v| v.params.as_ref())
        .and_then(|v| v.seed)
        .is_none()
    {
        g.seed = getrandom::u32().map_err(|_| "随机源不可用")?;
    }
    Ok(g)
}
pub fn preview(p: &Page, f: &Panel) -> Result<Generation, String> {
    let artist = p.artist.clone().unwrap_or_else(recipe);
    let a = artist.params.unwrap_or_else(defaults);
    let medium = a.model == MODELS[1].1;
    let v4 = a.model.starts_with("nai-diffusion-4-");
    let quality = if a.quality == Some(true) {
        match a.model.as_str() {
            "nai-diffusion-4-full" => "no text, best quality, very aesthetic, absurdres",
            "nai-diffusion-4-curated-preview" => {
                "rating:general, best quality, very aesthetic, absurdres"
            }
            "nai-diffusion-4-5-curated" => {
                "very aesthetic, masterpiece, no text, -0.8::feet::, rating:general"
            }
            _ => "very aesthetic, masterpiece, no text",
        }
    } else {
        ""
    };
    let mut prompt = join(&[&artist.prompt, &p.scene, &f.prompt, quality]);
    let mut negative = join(&[&artist.negative, &p.scene_negative, &f.negative]);
    let mut anchors = f.anchors.clone();
    if p.whole {
        anchors.clear();
        prompt = join(&[&prompt, "comic page", &format!("{} panels", p.panels.len())]);
        let mut seen = std::collections::HashSet::new();
        for (j, t) in p.panels.iter().enumerate() {
            let [x, y, w, h] = t.rect;
            let pos = |v: f64| {
                if v < 0.37 {
                    0
                } else if v > 0.63 {
                    2
                } else {
                    1
                }
            };
            prompt += &format!(
                ", panel {} ({} {}): {}",
                j + 1,
                ["top", "middle", "bottom"][pos(y + h / 2.)],
                ["left", "center", "right"][pos(x + w / 2.)],
                t.prompt
            );
            if seen.insert(&t.negative) {
                negative = join(&[&negative, &t.negative])
            }
            let mut actors = t.anchors.iter().filter(|a| a.enabled).cloned().peekable();
            if actors.peek().is_none() && !t.prompt.is_empty() {
                anchors.push(Anchor {
                    id: t.id.clone(),
                    enabled: true,
                    center: [x + w / 2., y + h / 2.],
                    role: Recipe {
                        name: "场景".into(),
                        prompt: t.prompt.clone(),
                        negative: t.negative.clone(),
                        params: None,
                    },
                });
            }
            for (i, mut role) in actors.enumerate() {
                role.center = [x + w * role.center[0], y + h * role.center[1]];
                role.id = format!("{}/{}", t.id, role.id);
                if i == 0 {
                    role.role.prompt = join(&[&t.prompt, &role.role.prompt])
                }
                anchors.push(role);
            }
        }
    }
    if medium {
        negative="lowres, artistic error, film grain, scan artifacts, worst quality, bad quality, jpeg artifacts, very displeasing, chromatic aberration, dithering, halftone, screentone, multiple views, logo, too many watermarks, negative space, blank page".into();
        for role in &mut anchors {
            role.role.negative.clear()
        }
    }
    if prompt.is_empty() {
        return Err("画面描述为空".into());
    }
    if anchors.iter().filter(|v| v.enabled).count() > if v4 { 6 } else { 24 } {
        return Err("角色及场景数量超出模型上限".into());
    }
    let reference = if f.no_reference {
        None
    } else {
        f.reference.clone().or_else(|| p.reference.clone())
    };
    if reference.is_some() && v4 && !a.model.starts_with("nai-diffusion-4-5-") {
        return Err("V4 不支持精准参考".into());
    }
    let [width, height] = bucket(p.width as f64 * f.rect[2], p.height as f64 * f.rect[3]);
    Ok(Generation {
        model: a.model,
        width,
        height,
        steps: if medium { 14 } else { a.steps },
        sampler: if medium {
            "k_euler_ancestral".into()
        } else {
            a.sampler
        },
        scale: a.scale,
        seed: a.seed.unwrap_or_default(),
        cfg_rescale: if medium { Some(0.) } else { a.cfg_rescale },
        quality: a.quality,
        variety: a.variety,
        prompt,
        negative,
        local_prompt: f.prompt.clone(),
        local_negative: f.negative.clone(),
        anchors,
        reference,
        strength: if v4 { a.strength.min(1.) } else { a.strength },
    })
}
pub fn free(s: &Generation, q: &Value, guide: bool) -> bool {
    !guide
        && s.reference.is_none()
        && s.steps <= 28
        && s.width * s.height <= 1048576
        && MODELS.iter().any(|m| m.1 == s.model)
        && if s.model.starts_with("nai-diffusion-5-") {
            q["opus"] == true && q["remaining"].as_f64().unwrap_or_default() > 0.
        } else {
            q["subscribed"] == true
        }
}
pub fn estimate(s: &Generation, q: &Value) -> u32 {
    let mut normal = s.clone();
    normal.reference = None;
    let area = (s.width * s.height) as f64;
    let raw = |steps: f64| area * (2.951823174884865e-6 + 5.753298233447344e-7 * steps);
    let cost = if free(&normal, q, false) {
        0
    } else if s.model == MODELS[1].1 {
        (raw(23.) / 1.75 * 1.5).ceil() as u32
    } else {
        (raw(s.steps as f64).ceil()
            * if s.model.starts_with("nai-diffusion-5-") {
                1.5
            } else {
                1.
            })
        .ceil() as u32
    };
    cost + if s.reference.is_some() { 5 } else { 0 }
}
pub fn payload(s: &Generation, guide: Option<&Page>, dir: &Path) -> Result<Value, String> {
    let v4 = s.model.starts_with("nai-diffusion-4-");
    let coord = |x: f64| {
        if v4 {
            ((x * 5.).floor().clamp(0., 4.) + 0.5) / 5.
        } else {
            x
        }
    };
    let captions = |neg: bool| {
        let chars:Vec<_>=s.anchors.iter().filter(|a|a.enabled).map(|a|json!({"char_caption":if neg{&a.role.negative}else{&a.role.prompt},"centers":[{"x":coord(a.center[0]),"y":coord(a.center[1])}]})).collect();
        json!({"base_caption":if neg{&s.negative}else{&s.prompt},"char_captions":chars})
    };
    let mut params = json!({"params_version":4,"width":s.width,"height":s.height,"scale":s.scale,"seed":s.seed,"steps":s.steps,"sampler":s.sampler,"n_samples":1,"noise_schedule":"karras","cfg_rescale":s.cfg_rescale.unwrap_or(0.),"ucPresetId":if s.model==MODELS[1].1{"heavy"}else{"none"},"qualityPresetId":if s.quality==Some(true){"standard"}else{"none"},"sm":false,"sm_dyn":false,"dynamic_thresholding":false,"controlnet_strength":1,"legacy":false,"add_original_image":true,"uncond_scale":1,"skip_cfg_above_sigma":(s.variety==Some(true)).then_some(58),"deliberate_euler_ancestral_bug":false,"prefer_brownian":true,"negative_prompt":s.negative,"v4_prompt":{"caption":captions(false),"use_coords":s.anchors.iter().any(|a|a.enabled),"use_order":true},"v4_negative_prompt":{"caption":captions(true),"legacy_uc":false}});
    if let Some(name) = &s.reference {
        let bytes = atelier_native_lab::reference(dir, name, v4, bucket)?;
        let mut key = [0u8; 32];
        getrandom::fill(&mut key).map_err(|_| "随机源不可用")?;
        let key = key.iter().map(|v| format!("{v:02x}")).collect::<String>();
        params["director_reference_images_cached"] =
            json!([{"cache_secret_key":key,"data":STANDARD.encode(bytes)}]);
        params["director_reference_descriptions"] =
            json!([{"caption":{"base_caption":"character","char_captions":[]},"legacy_uc":false}]);
        params["director_reference_information_extracted"] = json!([1]);
        params["director_reference_strength_values"] = json!([s.strength]);
        params["director_reference_secondary_strength_values"] = json!([0]);
    }
    if let Some(p) = guide {
        params["image"] = json!(STANDARD.encode(atelier_native_lab::guide(p, s.width, s.height)?));
        params["strength"] = json!(p.guide);
        params["noise"] = json!(0);
        params["extra_noise_seed"] = json!(s.seed.saturating_sub(1));
    }
    Ok(
        json!({"input":s.prompt,"model":s.model,"action":if guide.is_some(){"img2img"}else{"generate"},"parameters":params}),
    )
}

#[test]
fn models_and_quota() {
    let quota = json!({"opus":true,"subscribed":true,"remaining":30});
    for (_, model) in MODELS {
        let mut p:Page=serde_json::from_value(json!({"id":"p","title":"x","width":832,"height":1216,"panels":[{"id":"p1","rect":[0.,0.,1.,1.],"prompt":"station","anchors":[{"id":"a","center":[0.22,0.65],"enabled":true,"role":{"name":"r","prompt":"red","negative":""}}]}]})).unwrap();
        let mut a = defaults();
        a.model = model.into();
        let mut r = recipe();
        r.params = Some(a);
        p.artist = Some(r);
        let mut s = build(&p, &p.panels[0]).unwrap();
        assert_eq!([s.width, s.height], [832, 1216]);
        assert!(free(&s, &quota, false));
        assert!(!free(&s, &Value::Null, false));
        assert!(!free(&s, &quota, true));
        assert_eq!(estimate(&s, &quota), 0);
        let v = payload(&s, None, Path::new(".")).unwrap();
        let x = &v["parameters"]["v4_prompt"]["caption"]["char_captions"][0]["centers"][0]["x"];
        assert_eq!(
            *x,
            if model.starts_with("nai-diffusion-4-") {
                0.3
            } else {
                0.22
            }
        );
        if model == MODELS[1].1 {
            assert_eq!(s.steps, 14)
        }
        s.reference = Some("ref.png".into());
        assert!(!free(&s, &quota, false));
        assert_eq!(estimate(&s, &quota), 5);
    }
}
