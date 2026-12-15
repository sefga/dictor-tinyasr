use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    AppCore, Capabilities, Source, State,
    memory::{Lang, Settings},
    speech::MAX_BLOCK,
};

const MAX_JSON: usize = 16 * 1024;

#[derive(Clone, Copy, Deserialize)]
pub(crate) enum Kind {
    Boot,
    Prepare,
    Capabilities,
    Trim,
    Poll,
    Down,
    Up,
    Stop,
    Cancel,
    GestureLost,
    Hide,
    Lock,
    Interrupted,
    CaptureReady,
    CaptureFailed,
    RouteLost,
    CaptureClosed,
    Memory,
    Open,
    SaveDraft,
    Retry,
    Delete,
    Clear,
    AudioDelete,
    Play,
    PlayerStopped,
    Settings,
    PrivateOnce,
    Copy,
    EffectResult,
    DismissResult,
}

#[derive(Deserialize)]
struct Envelope {
    v: u32,
    kind: Kind,
    seq: u64,
    id: Option<String>,
    #[serde(rename = "gen")]
    generation: Option<Generation>,
    #[serde(rename = "tsMs")]
    ts_ms: Option<u64>,
    #[serde(default = "empty_object")]
    payload: Value,
}

#[derive(Clone, Deserialize, PartialEq, serde::Serialize)]
#[serde(untagged)]
pub(crate) enum Generation {
    Number(u64),
    Marker(String),
}

impl Generation {
    pub fn number(&self) -> Option<u64> {
        use std::hash::{DefaultHasher, Hash, Hasher};
        match self {
            Self::Number(number) if *number > 0 => Some(*number),
            Self::Marker(marker)
                if !marker.is_empty()
                    && marker.len() <= 48
                    && marker
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-') =>
            {
                let mut hash = DefaultHasher::new();
                marker.hash(&mut hash);
                Some(hash.finish().max(1))
            }
            _ => None,
        }
    }

    pub fn token_prefix(&self) -> String {
        match self {
            Self::Number(number) => number.to_string(),
            Self::Marker(marker) => marker.clone(),
        }
    }
}

fn empty_object() -> Value {
    json!({})
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Payload {
    #[serde(alias = "root")]
    pub root_dir: Option<String>,
    #[serde(rename = "gen")]
    pub generation: Option<Generation>,
    pub ts_ms: Option<u64>,
    pub elapsed_ms: Option<u64>,
    pub lang: Option<Lang>,
    pub private_mode: Option<bool>,
    pub trial: Option<bool>,
    pub collapsed: Option<bool>,
    pub critical: Option<bool>,
    pub reason: Option<String>,
    pub rate: Option<u32>,
    pub token: Option<String>,
    pub ok: Option<bool>,
    pub force: Option<bool>,
    pub retry_kind: Option<String>,
    #[serde(rename = "source")]
    pub capture_source: Option<String>,
    #[serde(skip)]
    pub source: Option<Source>,
    #[serde(skip)]
    pub caps: Capabilities,
    #[serde(skip)]
    raw: Value,
}

impl Payload {
    pub fn settings(&self, previous: &Settings) -> Option<Settings> {
        let mut settings = serde_json::to_value(previous).ok()?;
        let fields = settings.as_object_mut()?;
        for (key, value) in self.raw.as_object()? {
            if key != "version"
                && let Some(field) = fields.get_mut(key)
            {
                *field = value.clone();
            }
        }
        let settings: Settings = serde_json::from_value(settings).ok()?;
        if !(0.0..=1.0).contains(&settings.rel_y)
            || !(0.25..=1.0).contains(&settings.alpha)
            || !(0.7..=1.5).contains(&settings.size)
        {
            return None;
        }
        Some(settings)
    }
}

fn parse(input: &str) -> Option<(Envelope, Option<i64>, Payload)> {
    use Kind::*;
    if input.len() > MAX_JSON {
        return None;
    }
    let envelope: Envelope = serde_json::from_str(input).ok()?;
    if envelope.v != 1 || !envelope.payload.is_object() {
        return None;
    }
    let id = match envelope.id.as_deref() {
        Some(id) if id.bytes().all(|b| b.is_ascii_digit()) => {
            Some(id.parse::<i64>().ok().filter(|&id| id > 0)?)
        }
        Some(_) => return None,
        None => None,
    };
    let mut p: Payload = serde_json::from_value(envelope.payload.clone()).ok()?;
    p.ts_ms = p.ts_ms.or(envelope.ts_ms);
    match envelope.kind {
        Boot => {
            if !p.root_dir.as_deref().is_some_and(|root| {
                !root.contains('\0') && std::path::Path::new(root).is_absolute()
            }) || p.generation.as_ref().and_then(Generation::number).is_none()
            {
                return None;
            }
        }
        Down => {
            p.source = Some(
                serde_json::from_value(json!(p.capture_source.as_deref().unwrap_or("screen")))
                    .ok()?,
            )
        }
        Capabilities => p.caps = serde_json::from_value(envelope.payload.clone()).ok()?,
        CaptureReady => {
            if id.is_none() || !matches!(p.rate, Some(16_000 | 44_100 | 48_000)) {
                return None;
            }
        }
        Up | Stop | GestureLost | CaptureFailed | RouteLost | CaptureClosed | Open | Delete
        | Play | Copy
            if id.is_none() =>
        {
            return None;
        }
        EffectResult
            if p.token
                .as_deref()
                .is_none_or(|token| token.is_empty() || token.len() > 80)
                || p.ok.is_none() =>
        {
            return None;
        }
        _ => {}
    }
    p.raw = envelope.payload.clone();
    Some((envelope, id, p))
}

pub fn handle_dispatch(core: &mut AppCore, json_in: &str) -> String {
    let Some((event, id, payload)) = parse(json_in) else {
        // Ошибка конверта не опрашивает рабочие потоки и не потребляет эффекты.
        let mut reply = core.snapshot(core.seq.unwrap_or(0), Vec::new());
        reply["recording"]["errorMessage"] = json!("Некорректное событие");
        return reply.to_string();
    };
    if !matches!(event.kind, Kind::Boot)
        && core.generation.is_some()
        && event.generation.as_ref().or(payload.generation.as_ref()) != core.generation.as_ref()
    {
        return core.snapshot(event.seq, Vec::new()).to_string();
    }
    if core.seq.is_some_and(|seq| event.seq <= seq) {
        if let (Kind::CaptureReady, Some(id)) = (event.kind, id)
            && (Some(id) != core.id() || !matches!(core.state, State::Starting | State::Recording))
        {
            core.release(id);
        }
    } else {
        core.seq = Some(event.seq);
        core.apply(event.kind, id, payload);
    }
    let effects = std::mem::take(&mut core.effects);
    core.snapshot(event.seq, effects).to_string()
}

pub fn handle_pcm(core: &AppCore, id: i64, samples: &[i16]) -> i32 {
    if id <= 0 || !(1..=MAX_BLOCK).contains(&samples.len()) {
        return 3;
    }
    core.input().map_or(1, |input| {
        input.pcm(id, samples.len(), |slot| {
            slot.copy_from_slice(samples);
            true
        })
    })
}

#[cfg(target_os = "android")]
mod android {
    use std::{
        panic::{AssertUnwindSafe, catch_unwind},
        ptr,
        sync::{Arc, Mutex, OnceLock, RwLock},
    };

    use jni::{
        JNIEnv,
        objects::{JClass, JShortArray, JString},
        sys::{jint, jlong, jstring},
    };

    use super::{AppCore, MAX_BLOCK, MAX_JSON, handle_dispatch};
    use crate::speech::Input;

    static CORE: OnceLock<Mutex<AppCore>> = OnceLock::new();
    static INPUT: RwLock<Option<Arc<Input>>> = RwLock::new(None);

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_app_dictor_local_Native_dispatch(
        mut env: JNIEnv,
        _class: JClass,
        event: JString,
    ) -> jstring {
        catch_unwind(AssertUnwindSafe(|| {
            let length = env
                .call_method(&event, "length", "()I", &[])
                .ok()?
                .i()
                .ok()?;
            if length as usize > MAX_JSON {
                return None;
            }
            let event: String = env.get_string(&event).ok()?.into();
            let mut core = CORE
                .get_or_init(|| Mutex::new(AppCore::new()))
                .lock()
                .ok()?;
            let response = handle_dispatch(&mut core, &event);
            let input = core.input();
            let changed = INPUT
                .read()
                .is_ok_and(|current| match (current.as_ref(), input) {
                    (Some(current), Some(input)) => !Arc::ptr_eq(current, input),
                    (None, None) => false,
                    _ => true,
                });
            if changed {
                *INPUT.write().ok()? = input.cloned();
            }
            Some(env.new_string(response).ok()?.into_raw())
        }))
        .ok()
        .flatten()
        .unwrap_or(ptr::null_mut())
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_app_dictor_local_Native_pcm(
        env: JNIEnv,
        _class: JClass,
        id: jlong,
        samples: JShortArray,
        count: jint,
    ) -> jint {
        catch_unwind(AssertUnwindSafe(|| {
            if id <= 0
                || !(1..=MAX_BLOCK as jint).contains(&count)
                || !env
                    .get_array_length(&samples)
                    .is_ok_and(|length| count <= length)
            {
                return 3;
            }
            let input = INPUT.try_read().ok().and_then(|input| input.clone());
            input.map_or(1, |input| {
                input.pcm(id, count as usize, |slot| {
                    env.get_short_array_region(&samples, 0, slot).is_ok()
                })
            })
        }))
        .unwrap_or(3)
    }
}
