//! Câblage des routes HTTP.

use actix_web::web;

use crate::handlers::{
    audit, auth, connections, debug, executions, health, notifications, oauth, orgs, plugins,
    presets, projects, settings, stats, templates, triggers, users, workspaces,
};

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/api")
            .route("/health", web::get().to(health::health))
            // Callback OAuth (public : appelé par le navigateur après consentement)
            .route("/oauth/{provider}/callback", web::get().to(oauth::callback))
            .service(
                web::scope("/auth")
                    .route("/register", web::post().to(auth::register))
                    .route("/login", web::post().to(auth::login))
                    .route("/login/{provider}", web::post().to(auth::oauth_login))
                    .route(
                        "/forgot-password",
                        web::post().to(auth::forgot_password),
                    )
                    .route("/reset-password", web::post().to(auth::reset_password))
                    .route("/refresh", web::post().to(auth::refresh))
                    .route("/logout", web::post().to(auth::logout)),
            )
            .service(
                web::scope("/users")
                    .route("/me", web::get().to(users::me))
                    .route("/me", web::put().to(users::update_me))
                    .route("/me/password", web::put().to(users::change_password))
                    .route("/me/sessions", web::get().to(users::sessions))
                    .route("/me/sessions/{id}", web::delete().to(users::revoke_session)),
            )
            .service(
                web::scope("/organizations")
                    .route("", web::post().to(orgs::create))
                    .route("", web::get().to(orgs::list))
                    .route("/{id}", web::get().to(orgs::get))
                    .route("/{id}", web::put().to(orgs::update))
                    .route("/{id}", web::delete().to(orgs::delete))
                    .route("/{id}/members", web::get().to(orgs::members))
                    .route("/{id}/members", web::post().to(orgs::add_member))
                    .route(
                        "/{id}/members/{user_id}",
                        web::put().to(orgs::change_member_role),
                    )
                    .route(
                        "/{id}/members/{user_id}",
                        web::delete().to(orgs::remove_member),
                    )
                    .route("/{id}/workspaces", web::post().to(workspaces::create))
                    .route("/{id}/workspaces", web::get().to(workspaces::list)),
            )
            .service(
                web::scope("/workspaces")
                    .route("/{id}", web::get().to(workspaces::get))
                    .route("/{id}", web::put().to(workspaces::update))
                    .route("/{id}", web::delete().to(workspaces::delete))
                    .route("/{id}/members", web::get().to(workspaces::members))
                    .route("/{id}/members", web::post().to(workspaces::add_member))
                    .route(
                        "/{id}/members/{user_id}",
                        web::put().to(workspaces::change_member_role),
                    )
                    .route(
                        "/{id}/members/{user_id}",
                        web::delete().to(workspaces::remove_member),
                    )
                    .route("/{id}/projects", web::post().to(projects::create))
                    .route("/{id}/projects", web::get().to(projects::list))
                    .route("/{id}/templates", web::get().to(templates::list_workspace))
                    .route("/{id}/schedules", web::get().to(triggers::list_schedules))
                    .route("/{id}/schedule-presets", web::get().to(presets::list))
                    .route("/{id}/schedule-presets", web::post().to(presets::create))
                    .route(
                        "/{id}/schedule-presets/{preset_id}",
                        web::delete().to(presets::delete),
                    )
                    .route("/{id}/connections", web::post().to(connections::create))
                    .route("/{id}/connections", web::get().to(connections::list))
                    .route(
                        "/{id}/connections/test",
                        web::post().to(connections::test_draft),
                    )
                    .route(
                        "/{id}/connections/{conn_id}",
                        web::get().to(connections::get),
                    )
                    .route(
                        "/{id}/connections/{conn_id}",
                        web::put().to(connections::update),
                    )
                    .route(
                        "/{id}/connections/{conn_id}",
                        web::delete().to(connections::delete),
                    )
                    .route(
                        "/{id}/connections/{conn_id}/test",
                        web::post().to(connections::test),
                    )
                    .route(
                        "/{id}/connections/{conn_id}/introspect",
                        web::post().to(connections::introspect),
                    )
                    .route("/{id}/settings", web::get().to(settings::get_workspace))
                    .route("/{id}/settings", web::put().to(settings::put_workspace))
                    .route("/{id}/plugins", web::post().to(plugins::install))
                    .route("/{id}/plugins", web::get().to(plugins::list))
                    .route(
                        "/{id}/plugins/{plugin_id}",
                        web::delete().to(plugins::uninstall),
                    )
                    .route("/{id}/audit", web::get().to(audit::list))
                    .route(
                        "/{id}/executions",
                        web::get().to(executions::list_workspace),
                    )
                    .route("/{id}/stats/executions", web::get().to(stats::executions))
                    .route(
                        "/{id}/stats/success-rate",
                        web::get().to(stats::success_rate),
                    )
                    .route("/{id}/stats/duration", web::get().to(stats::duration))
                    .route("/{id}/stats/volume", web::get().to(stats::volume))
                    .route(
                        "/{id}/stats/top-pipelines",
                        web::get().to(stats::top_pipelines),
                    )
                    .route("/{id}/stats/top-errors", web::get().to(stats::top_errors))
                    .route("/{id}/oauth/{provider}/start", web::post().to(oauth::start)),
            )
            .service(
                web::scope("/projects")
                    .route("/{id}", web::get().to(projects::get))
                    .route("/{id}", web::put().to(projects::update))
                    .route("/{id}", web::delete().to(projects::delete))
                    .route("/{id}/copy", web::post().to(projects::copy))
                    .route("/{id}/templates", web::post().to(templates::create))
                    .route("/{id}/templates", web::get().to(templates::list))
                    .route(
                        "/{id}/templates/overview",
                        web::get().to(templates::overview),
                    )
                    .route("/{id}/templates/import", web::post().to(templates::import))
                    .route("/{id}/settings", web::get().to(settings::get_project))
                    .route("/{id}/settings", web::put().to(settings::put_project)),
            )
            .service(
                web::scope("/templates")
                    .route("/{id}", web::get().to(templates::get))
                    .route("/{id}", web::put().to(templates::update))
                    .route("/{id}", web::delete().to(templates::delete))
                    .route("/{id}/export", web::get().to(templates::export))
                    .route("/{id}/callers", web::get().to(templates::callers))
                    .route("/{id}/copy", web::post().to(templates::copy))
                    .route(
                        "/{id}/permissions",
                        web::get().to(templates::list_permissions),
                    )
                    .route(
                        "/{id}/permissions",
                        web::post().to(templates::add_permission),
                    )
                    .route(
                        "/{id}/permissions/{user_id}",
                        web::put().to(templates::change_permission),
                    )
                    .route(
                        "/{id}/permissions/{user_id}",
                        web::delete().to(templates::remove_permission),
                    )
                    .route("/{id}/versions", web::post().to(templates::save_version))
                    .route("/{id}/versions", web::get().to(templates::list_versions))
                    .route("/{id}/versions/{n}", web::get().to(templates::get_version))
                    .route("/{id}/rollback/{n}", web::post().to(templates::rollback))
                    .route("/{id}/settings", web::get().to(settings::get_pipeline))
                    .route("/{id}/settings", web::put().to(settings::put_pipeline))
                    .route("/{id}/execute", web::post().to(executions::execute))
                    .route("/{id}/debug", web::get().to(debug::debug_ws))
                    .route("/{id}/executions", web::get().to(executions::list))
                    .route("/{id}/triggers", web::post().to(triggers::create))
                    .route("/{id}/triggers", web::get().to(triggers::list))
                    .route(
                        "/{id}/triggers/{trigger_id}",
                        web::put().to(triggers::update),
                    )
                    .route(
                        "/{id}/triggers/{trigger_id}",
                        web::delete().to(triggers::delete),
                    )
                    .route(
                        "/{id}/triggers/{trigger_id}/toggle",
                        web::put().to(triggers::toggle),
                    )
                    .route("/{id}/notifications", web::post().to(notifications::create))
                    .route("/{id}/notifications", web::get().to(notifications::list))
                    .route(
                        "/{id}/notifications/{nid}",
                        web::put().to(notifications::update),
                    )
                    .route(
                        "/{id}/notifications/{nid}",
                        web::delete().to(notifications::delete),
                    ),
            )
            .service(
                web::scope("/notifications")
                    .route("", web::get().to(notifications::inbox))
                    .route("/read-all", web::put().to(notifications::mark_all_read))
                    .route("/{id}/read", web::put().to(notifications::mark_read)),
            )
            .route("/hooks/{path}", web::post().to(triggers::receive_webhook))
            .service(
                web::scope("/executions")
                    .route("/{id}", web::get().to(executions::get))
                    .route("/{id}/logs", web::get().to(executions::logs))
                    .route("/{id}/cancel", web::post().to(executions::cancel))
                    .route("/{id}/resume", web::post().to(executions::resume)),
            )
            .service(
                web::scope("/settings")
                    .route("/instance", web::get().to(settings::get_instance))
                    .route("/instance", web::put().to(settings::put_instance))
                    .route("/oauth-providers", web::get().to(oauth::list_providers))
                    .route("/oauth-providers", web::put().to(oauth::put_provider)),
            ),
    );
}
