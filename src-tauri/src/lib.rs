use pf_core::config::default_data_dir;
use pf_ipc::AppState;
use tauri::Manager;

/// 启动 PixelForge 桌面应用并注册全部 IPC 命令。
///
/// # 异常
/// 配置、数据库或 Tauri 初始化失败时由 Tauri 运行时输出错误并退出。
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let state = AppState::new(default_data_dir().join("config.toml"))?;
            state.attach_observer(app.handle().clone());
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            pf_ipc::commands::open_image,
            pf_ipc::commands::decode_bytes,
            pf_ipc::commands::detect_sensitive,
            pf_ipc::commands::apply_mask,
            pf_ipc::commands::add_annotation,
            pf_ipc::commands::update_annotation,
            pf_ipc::commands::delete_annotation,
            pf_ipc::commands::crop_image,
            pf_ipc::commands::resize_image,
            pf_ipc::commands::apply_preset,
            pf_ipc::commands::render_preview,
            pf_ipc::commands::convert,
            pf_ipc::commands::clear_metadata,
            pf_ipc::commands::infer_superres,
            pf_ipc::commands::inpaint,
            pf_ipc::commands::matting,
            pf_ipc::commands::build_animation,
            pf_ipc::commands::run_batch,
            pf_ipc::commands::cancel_job,
            pf_ipc::commands::save_recipe,
            pf_ipc::commands::list_recipes,
            pf_ipc::commands::rename_output,
            pf_ipc::commands::download_model,
            pf_ipc::commands::export_metrics,
        ])
        .run(tauri::generate_context!())
        .expect("启动图匠 PixelForge 失败");
}
