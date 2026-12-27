use crate::capture::android::{AndroidCaptureBackend, AndroidEventSink, ANDROID_APP_ID};
use crate::capture::{CaptureEvent, FieldVerification, FocusContext};
use crate::keychain::{get_or_create_db_key, KeychainError, SecretStore};
use crate::runtime::CoreRuntime;
use crate::storage::SearchFilters;
use jni::objects::{GlobalRef, JClass, JObject, JString, JValue};
use jni::sys::{jboolean, jint, jlong, jstring, JNI_FALSE, JNI_TRUE};
use jni::{JNIEnv, JavaVM};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Emitter};

static JAVA_VM: OnceLock<JavaVM> = OnceLock::new();
static NATIVE_BRIDGE_CLASS: OnceLock<GlobalRef> = OnceLock::new();
static APP_CONTEXT: OnceLock<GlobalRef> = OnceLock::new();
static APP_HANDLE: Mutex<Option<AppHandle>> = Mutex::new(None);

pub fn register_app_handle(handle: AppHandle) {
    *APP_HANDLE.lock().unwrap() = Some(handle);
}

fn cache_jvm_refs(env: &mut JNIEnv, cls: &JClass, context: &JObject) -> Result<(), String> {
    if JAVA_VM.get().is_none() {
        let vm = env.get_java_vm().map_err(|e| e.to_string())?;
        let _ = JAVA_VM.set(vm);
    }
    if NATIVE_BRIDGE_CLASS.get().is_none() {
        let global_cls = env.new_global_ref(cls).map_err(|e| e.to_string())?;
        let _ = NATIVE_BRIDGE_CLASS.set(global_cls);
    }
    if APP_CONTEXT.get().is_none() {
        let app_ctx = env
            .call_method(context, "getApplicationContext", "()Landroid/content/Context;", &[])
            .and_then(|v| v.l())
            .map_err(|e| e.to_string())?;
        let global_ctx = env.new_global_ref(app_ctx).map_err(|e| e.to_string())?;
        let _ = APP_CONTEXT.set(global_ctx);
    }
    Ok(())
}

struct AndroidKeystoreStore;

impl SecretStore for AndroidKeystoreStore {
    fn get_secret(&self) -> Result<Option<String>, KeychainError> {
        let vm = JAVA_VM
            .get()
            .ok_or_else(|| KeychainError::Unavailable("JavaVM not initialized".to_string()))?;
        let cls_ref = NATIVE_BRIDGE_CLASS.get().ok_or_else(|| {
            KeychainError::Unavailable("DraftkeepNative class not cached".to_string())
        })?;
        let ctx_ref = APP_CONTEXT.get().ok_or_else(|| {
            KeychainError::Unavailable("Android Context not cached".to_string())
        })?;

        let mut env = vm
            .attach_current_thread()
            .map_err(|e| KeychainError::Unavailable(format!("JNI attach failed: {}", e)))?;
        let cls = <&JClass>::from(cls_ref.as_obj());
        let res = env.call_static_method(
            cls,
            "keystoreGetSecret",
            "(Landroid/content/Context;)Ljava/lang/String;",
            &[JValue::Object(ctx_ref.as_obj())],
        );
        match res {
            Ok(val) => {
                let obj = val
                    .l()
                    .map_err(|e| KeychainError::Unavailable(e.to_string()))?;
                if obj.is_null() {
                    Ok(None)
                } else {
                    let s: String = env
                        .get_string(&JString::from(obj))
                        .map_err(|e| KeychainError::Unavailable(e.to_string()))?
                        .into();
                    Ok(Some(s))
                }
            }
            Err(e) => {
                let detail = take_java_exception_message(&mut env)
                    .unwrap_or_else(|| e.to_string());
                Err(KeychainError::Unavailable(detail))
            }
        }
    }

    fn set_secret(&self, secret: &str) -> Result<(), KeychainError> {
        let vm = JAVA_VM
            .get()
            .ok_or_else(|| KeychainError::Unavailable("JavaVM not initialized".to_string()))?;
        let cls_ref = NATIVE_BRIDGE_CLASS.get().ok_or_else(|| {
            KeychainError::Unavailable("DraftkeepNative class not cached".to_string())
        })?;
        let ctx_ref = APP_CONTEXT.get().ok_or_else(|| {
            KeychainError::Unavailable("Android Context not cached".to_string())
        })?;

        let mut env = vm
            .attach_current_thread()
            .map_err(|e| KeychainError::Unavailable(format!("JNI attach failed: {}", e)))?;
        let j_secret = env
            .new_string(secret)
            .map_err(|e| KeychainError::Unavailable(e.to_string()))?;
        let cls = <&JClass>::from(cls_ref.as_obj());
        let res = env.call_static_method(
            cls,
            "keystoreSetSecret",
            "(Landroid/content/Context;Ljava/lang/String;)V",
            &[
                JValue::Object(ctx_ref.as_obj()),
                JValue::Object(&j_secret),
            ],
        );
        if let Err(e) = res {
            let detail =
                take_java_exception_message(&mut env).unwrap_or_else(|| e.to_string());
            return Err(KeychainError::Unavailable(detail));
        }
        Ok(())
    }
}

fn take_java_exception_message(env: &mut JNIEnv) -> Option<String> {
    if !env.exception_check().unwrap_or(false) {
        return None;
    }
    let exc = env.exception_occurred().ok()?;
    let _ = env.exception_clear();
    let msg_obj = env
        .call_method(&exc, "getMessage", "()Ljava/lang/String;", &[])
        .ok()?
        .l()
        .ok()?;
    if msg_obj.is_null() {
        return Some("Keystore threw exception".to_string());
    }
    env.get_string(&JString::from(msg_obj))
        .ok()
        .map(|s| s.into())
}

fn read_string(env: &mut JNIEnv, s: &JString) -> String {
    if s.is_null() {
        return String::new();
    }
    env.get_string(s)
        .map(|j| j.into())
        .unwrap_or_default()
}

fn read_opt_string(env: &mut JNIEnv, s: &JString) -> Option<String> {
    if s.is_null() {
        return None;
    }
    let val: String = env.get_string(s).ok()?.into();
    if val.is_empty() {
        None
    } else {
        Some(val)
    }
}

fn to_jstring(env: &mut JNIEnv, value: &str) -> jstring {
    env.new_string(value)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

fn verification_from_code(code: jint) -> FieldVerification {
    match code {
        1 => FieldVerification::VerifiedNonPassword,
        2 => FieldVerification::VerifiedPassword,
        3 => FieldVerification::SecureInputActive,
        _ => FieldVerification::Unverified,
    }
}

fn emit_status_changed_if_ui_ready() {
    if let (Some(app), Some(core)) = (APP_HANDLE.lock().unwrap().clone(), CoreRuntime::get()) {
        let _ = app.emit("status-changed", core.build_status(None));
    }
}

pub fn notify_pause_state_changed(paused: bool) {
    let (Some(vm), Some(cls_ref), Some(ctx_ref)) =
        (JAVA_VM.get(), NATIVE_BRIDGE_CLASS.get(), APP_CONTEXT.get())
    else {
        return;
    };
    if let Ok(mut env) = vm.attach_current_thread() {
        let cls = <&JClass>::from(cls_ref.as_obj());
        let _ = env.call_static_method(
            cls,
            "onPauseStateChangedFromRust",
            "(Landroid/content/Context;Z)V",
            &[
                JValue::Object(ctx_ref.as_obj()),
                JValue::Bool(if paused { JNI_TRUE } else { JNI_FALSE }),
            ],
        );
        let _ = env.exception_clear();
    }
}

pub fn notify_config_changed() {
    let (Some(vm), Some(cls_ref), Some(ctx_ref)) =
        (JAVA_VM.get(), NATIVE_BRIDGE_CLASS.get(), APP_CONTEXT.get())
    else {
        return;
    };
    if let Ok(mut env) = vm.attach_current_thread() {
        let cls = <&JClass>::from(cls_ref.as_obj());
        let _ = env.call_static_method(
            cls,
            "onConfigChangedFromRust",
            "(Landroid/content/Context;)V",
            &[JValue::Object(ctx_ref.as_obj())],
        );
        let _ = env.exception_clear();
    }
}

pub fn open_system_settings(kind: &str) -> Result<(), String> {
    let vm = JAVA_VM
        .get()
        .ok_or_else(|| "Android JVM bridge is not initialized".to_string())?;
    let cls_ref = NATIVE_BRIDGE_CLASS
        .get()
        .ok_or_else(|| "DraftkeepNative class is not cached".to_string())?;
    let ctx_ref = APP_CONTEXT
        .get()
        .ok_or_else(|| "Android context is not cached".to_string())?;

    let mut env = vm
        .attach_current_thread()
        .map_err(|e| format!("JNI attach failed: {}", e))?;
    let j_kind = env.new_string(kind).map_err(|e| e.to_string())?;
    let cls = <&JClass>::from(cls_ref.as_obj());
    let ok = env
        .call_static_method(
            cls,
            "openSystemSettings",
            "(Landroid/content/Context;Ljava/lang/String;)Z",
            &[JValue::Object(ctx_ref.as_obj()), JValue::Object(&j_kind)],
        )
        .and_then(|v| v.z())
        .map_err(|e| {
            let _ = env.exception_clear();
            e.to_string()
        })?;
    if ok {
        Ok(())
    } else {
        Err(format!("Failed to open Android settings target '{}'", kind))
    }
}

#[no_mangle]
pub extern "system" fn Java_com_draftkeep_app_DraftkeepNative_ensureInitialized(
    mut env: JNIEnv,
    cls: JClass,
    context: JObject,
    config_dir: JString,
    data_dir: JString,
) -> jboolean {
    if cache_jvm_refs(&mut env, &cls, &context).is_err() {
        return JNI_FALSE;
    }

    if CoreRuntime::get().is_some() {
        return JNI_TRUE;
    }

    let cfg_path = PathBuf::from(read_string(&mut env, &config_dir));
    let data_path = PathBuf::from(read_string(&mut env, &data_dir));
    let key_store = AndroidKeystoreStore;
    let key_result = get_or_create_db_key(&key_store).map_err(|e| e.to_string());
    let sink = AndroidEventSink::new();
    let backend = Box::new(AndroidCaptureBackend::new(sink.clone()));

    CoreRuntime::init_or_get(
        cfg_path,
        data_path,
        key_result,
        backend,
        Some(ANDROID_APP_ID.to_string()),
        Some(sink),
    );
    JNI_TRUE
}

#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub extern "system" fn Java_com_draftkeep_app_DraftkeepNative_submitTextState(
    mut env: JNIEnv,
    _cls: JClass,
    app_id: JString,
    process_name: JString,
    window_title: JString,
    window_handle_id: jlong,
    element_id: JString,
    text: JString,
    verification_code: jint,
    is_sensitive: jboolean,
    timestamp_ms: jlong,
) -> jboolean {
    let Some(core) = CoreRuntime::get() else {
        return JNI_FALSE;
    };
    let Some(ref sink) = core.android_sink else {
        return JNI_FALSE;
    };
    let ctx = FocusContext {
        app_id: read_string(&mut env, &app_id),
        process_name: read_string(&mut env, &process_name),
        window_title: read_string(&mut env, &window_title),
        window_handle_id: window_handle_id.max(0) as u64,
        element_id: read_opt_string(&mut env, &element_id),
        process_id: None,
    };
    let sent = sink.send_event(CaptureEvent::TextState {
        context: ctx,
        text: read_string(&mut env, &text),
        verification: verification_from_code(verification_code),
        is_sensitive: is_sensitive == JNI_TRUE,
        timestamp_ms,
    });
    if sent { JNI_TRUE } else { JNI_FALSE }
}

#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub extern "system" fn Java_com_draftkeep_app_DraftkeepNative_submitFocusChanged(
    mut env: JNIEnv,
    _cls: JClass,
    from_app_id: JString,
    from_window_id: jlong,
    from_element_id: JString,
    to_app_id: JString,
    to_process_name: JString,
    to_window_title: JString,
    to_window_id: jlong,
    to_element_id: JString,
    timestamp_ms: jlong,
) -> jboolean {
    let Some(core) = CoreRuntime::get() else {
        return JNI_FALSE;
    };
    let Some(ref sink) = core.android_sink else {
        return JNI_FALSE;
    };
    let from = read_opt_string(&mut env, &from_app_id).map(|app| FocusContext {
        process_name: app.clone(),
        app_id: app,
        window_title: String::new(),
        window_handle_id: from_window_id.max(0) as u64,
        element_id: read_opt_string(&mut env, &from_element_id),
        process_id: None,
    });
    let to = FocusContext {
        app_id: read_string(&mut env, &to_app_id),
        process_name: read_string(&mut env, &to_process_name),
        window_title: read_string(&mut env, &to_window_title),
        window_handle_id: to_window_id.max(0) as u64,
        element_id: read_opt_string(&mut env, &to_element_id),
        process_id: None,
    };
    let sent = sink.send_event(CaptureEvent::FocusChanged {
        from,
        to,
        timestamp_ms,
    });
    if sent { JNI_TRUE } else { JNI_FALSE }
}

#[no_mangle]
pub extern "system" fn Java_com_draftkeep_app_DraftkeepNative_submitServiceStatus(
    mut env: JNIEnv,
    _cls: JClass,
    connected: jboolean,
    notice: JString,
) {
    let Some(core) = CoreRuntime::get() else {
        return;
    };
    if let Some(ref sink) = core.android_sink {
        let note = read_opt_string(&mut env, &notice);
        let is_connected = connected == JNI_TRUE;
        sink.set_service_connected(is_connected, note.clone());
        // Update shared status synchronously so immediate status-changed events never carry stale state.
        core.pipeline.set_platform_status(crate::capture::android::android_status(
            is_connected,
            note,
        ));
        emit_status_changed_if_ui_ready();
    }
}

#[no_mangle]
pub extern "system" fn Java_com_draftkeep_app_DraftkeepNative_searchEntriesJson(
    mut env: JNIEnv,
    _cls: JClass,
    query: JString,
    app_id: JString,
    pinned_only: jboolean,
    limit: jint,
    offset: jint,
) -> jstring {
    let Some(core) = CoreRuntime::get() else {
        return to_jstring(&mut env, "[]");
    };
    let q = read_string(&mut env, &query);
    let filters = SearchFilters {
        app_id: read_opt_string(&mut env, &app_id),
        pinned_only: pinned_only == JNI_TRUE,
        since_ms: None,
        until_ms: None,
    };
    let json = match core.search_entries(q, filters, limit.max(1) as usize, offset.max(0) as usize)
    {
        Ok(rows) => serde_json::to_string(&rows).unwrap_or_else(|_| "[]".to_string()),
        Err(_) => "[]".to_string(),
    };
    to_jstring(&mut env, &json)
}

#[no_mangle]
pub extern "system" fn Java_com_draftkeep_app_DraftkeepNative_getEntryJson(
    mut env: JNIEnv,
    _cls: JClass,
    id: jlong,
) -> jstring {
    let Some(core) = CoreRuntime::get() else {
        return std::ptr::null_mut();
    };
    match core.get_entry(id) {
        Ok(Some(detail)) => match serde_json::to_string(&detail) {
            Ok(json) => to_jstring(&mut env, &json),
            Err(_) => std::ptr::null_mut(),
        },
        _ => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "system" fn Java_com_draftkeep_app_DraftkeepNative_setEntryPinned(
    _env: JNIEnv,
    _cls: JClass,
    id: jlong,
    pinned: jboolean,
) -> jboolean {
    let Some(core) = CoreRuntime::get() else {
        return JNI_FALSE;
    };
    if core
        .set_entry_pinned(id, pinned == JNI_TRUE)
        .unwrap_or(false)
    {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[no_mangle]
pub extern "system" fn Java_com_draftkeep_app_DraftkeepNative_deleteEntry(
    _env: JNIEnv,
    _cls: JClass,
    id: jlong,
) -> jboolean {
    let Some(core) = CoreRuntime::get() else {
        return JNI_FALSE;
    };
    if core.delete_entry(id).unwrap_or(false) {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[no_mangle]
pub extern "system" fn Java_com_draftkeep_app_DraftkeepNative_wipeApp(
    mut env: JNIEnv,
    _cls: JClass,
    app_id: JString,
) -> jlong {
    let Some(core) = CoreRuntime::get() else {
        return -1;
    };
    let target = read_string(&mut env, &app_id);
    if target.trim().is_empty() {
        return -1;
    }
    match core.wipe_app(target) {
        Ok(deleted) => {
            if deleted > 0 {
                emit_status_changed_if_ui_ready();
            }
            deleted as jlong
        }
        Err(_) => -1,
    }
}

#[no_mangle]
pub extern "system" fn Java_com_draftkeep_app_DraftkeepNative_setPaused(
    _env: JNIEnv,
    _cls: JClass,
    paused: jboolean,
) -> jboolean {
    let Some(core) = CoreRuntime::get() else {
        return JNI_FALSE;
    };
    match core.set_paused(paused == JNI_TRUE) {
        Ok(next) => {
            emit_status_changed_if_ui_ready();
            notify_pause_state_changed(next);
            if next { JNI_TRUE } else { JNI_FALSE }
        }
        Err(_) => {
            if core.is_paused() { JNI_TRUE } else { JNI_FALSE }
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_draftkeep_app_DraftkeepNative_isPaused(
    _env: JNIEnv,
    _cls: JClass,
) -> jboolean {
    match CoreRuntime::get() {
        Some(core) if core.is_paused() => JNI_TRUE,
        Some(_) => JNI_FALSE,
        None => JNI_TRUE,
    }
}

#[no_mangle]
pub extern "system" fn Java_com_draftkeep_app_DraftkeepNative_getThemeMode(
    mut env: JNIEnv,
    _cls: JClass,
) -> jstring {
    let mode = match CoreRuntime::get() {
        Some(core) => match core.current_config().theme {
            crate::config::ThemeMode::Light => "light",
            crate::config::ThemeMode::Dark => "dark",
            crate::config::ThemeMode::System => "system",
        },
        None => "system",
    };
    to_jstring(&mut env, mode)
}

#[no_mangle]
pub extern "system" fn Java_com_draftkeep_app_DraftkeepNative_isPillEnabledForApp(
    mut env: JNIEnv,
    _cls: JClass,
    app_id: JString,
    window_title: JString,
) -> jboolean {
    let Some(core) = CoreRuntime::get() else {
        return JNI_FALSE;
    };
    let app = read_string(&mut env, &app_id);
    let title = read_string(&mut env, &window_title);
    if core.is_pill_enabled_for_app(&app, &title) {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[no_mangle]
pub extern "system" fn Java_com_draftkeep_app_DraftkeepNative_setPendingSharedText(
    mut env: JNIEnv,
    _cls: JClass,
    text: JString,
) {
    let value = read_string(&mut env, &text);
    if let Some(core) = CoreRuntime::get() {
        core.set_pending_shared_text(value.clone());
    }
    if let Some(app) = APP_HANDLE.lock().unwrap().clone() {
        let _ = app.emit("shared-text-received", value);
    }
}

#[no_mangle]
pub extern "system" fn Java_com_draftkeep_app_DraftkeepNative_getStatusJson(
    mut env: JNIEnv,
    _cls: JClass,
) -> jstring {
    let Some(core) = CoreRuntime::get() else {
        return to_jstring(&mut env, "{}");
    };
    let json = serde_json::to_string(&core.build_status(None)).unwrap_or_else(|_| "{}".to_string());
    to_jstring(&mut env, &json)
}
