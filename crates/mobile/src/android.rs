//! What the library needs from Android before anything else runs: the app's context, which the
//! audio output and the certificate check both ask the system through.

use jni::objects::{JClass, JObject};
use jni::{EnvUnowned, Outcome};

/// Called once by `Native.attach`, before a [`crate::Core`] is made.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_smolsame_fuka_core_Native_attach<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    context: JObject<'local>,
) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Debug)
            .with_tag("fuka")
            .with_filter(
                android_logger::FilterBuilder::new()
                    .parse("info,fuka_mobile=debug,engine=debug,youtube=debug,ytmusic=debug,sound=debug")
                    .build(),
            ),
    );
    let attached = env.with_env(|env| -> jni::errors::Result<()> {
        let machine = env.get_java_vm()?;
        let kept = env.new_global_ref(&context)?;
        // SAFETY: both pointers stay valid for the life of the process, since the reference is
        // leaked below and the app attaches once.
        unsafe {
            ndk_context::initialize_android_context(machine.get_raw().cast(), kept.as_raw().cast());
        }
        std::mem::forget(kept);
        rustls_platform_verifier::android::init_with_env(env, context)
    });
    if !matches!(attached.into_outcome(), Outcome::Ok(())) {
        log::error!("mobile: cannot attach to android");
    }
}
