//! All HTTP routes under `/api`, collected via `utoipa-axum` so the router and OpenAPI cannot drift.

pub mod cards;
pub mod changes;
pub mod deliveries;
pub mod dispatcher;
pub mod events;
pub mod health;
pub mod home;
pub mod lead;
pub mod notes;
pub mod ops;
pub mod projects;
pub mod requests;
pub mod roles;
pub mod runs;
pub mod session;
pub mod settings;
pub mod setup;

use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::state::ServerState;

/// Every `(method, path)` served by `/api` (plan §13.2, including the two C16 delivery stubs).
pub const ROUTES: &[(&str, &str)] = &[
    ("GET", "/api/health"),
    ("GET", "/api/whoami"),
    ("POST", "/api/session"),
    ("DELETE", "/api/session"),
    ("POST", "/api/session/codes"),
    ("GET", "/api/events"),
    ("GET", "/api/events/families"),
    ("GET", "/api/stream"),
    ("GET", "/api/projects"),
    ("POST", "/api/projects"),
    ("GET", "/api/projects/{slug}"),
    ("PATCH", "/api/projects/{slug}"),
    ("POST", "/api/projects/{slug}/archive"),
    ("POST", "/api/projects/{slug}/unarchive"),
    ("PUT", "/api/projects/{slug}/links/{to}"),
    ("DELETE", "/api/projects/{slug}/links/{to}"),
    ("GET", "/api/projects/{slug}/spec"),
    ("PUT", "/api/projects/{slug}/spec"),
    ("GET", "/api/projects/{slug}/spec/versions"),
    ("GET", "/api/projects/{slug}/spec/versions/{version}"),
    ("GET", "/api/projects/{slug}/repos"),
    ("POST", "/api/projects/{slug}/repos"),
    ("PATCH", "/api/projects/{slug}/repos/{name}"),
    ("DELETE", "/api/projects/{slug}/repos/{name}"),
    ("GET", "/api/setup"),
    ("GET", "/api/config"),
    ("GET", "/api/ops/harnesses"),
    ("GET", "/api/ops/incidents"),
    ("GET", "/api/ops/consumption"),
    ("GET", "/api/ops/performance"),
    ("GET", "/api/ops/diagnostic"),
    ("GET", "/api/roles"),
    ("PUT", "/api/roles/{name}"),
    ("GET", "/api/settings"),
    ("PUT", "/api/settings/{key}"),
    ("GET", "/api/cards"),
    ("POST", "/api/cards"),
    ("GET", "/api/cards/{id}"),
    ("PATCH", "/api/cards/{id}"),
    ("POST", "/api/cards/{id}/move"),
    ("POST", "/api/cards/{id}/take"),
    ("POST", "/api/cards/{id}/review"),
    ("POST", "/api/cards/{id}/freeze"),
    ("POST", "/api/cards/{id}/unfreeze"),
    ("POST", "/api/cards/{id}/relaunch"),
    ("POST", "/api/cards/{id}/archive"),
    ("POST", "/api/cards/{id}/proposal"),
    ("GET", "/api/cards/{id}/comments"),
    ("POST", "/api/cards/{id}/comments"),
    ("GET", "/api/cards/{id}/why"),
    ("GET", "/api/cards/{id}/changes"),
    ("GET", "/api/cards/{id}/changes/file"),
    ("GET", "/api/cards/{id}/runs"),
    ("GET", "/api/cards/{id}/requests"),
    ("POST", "/api/cards/{id}/requests"),
    ("POST", "/api/cards/{id}/gestures"),
    ("GET", "/api/requests"),
    ("GET", "/api/requests/{id}"),
    ("POST", "/api/requests/{id}/answer"),
    ("POST", "/api/requests/{id}/applied"),
    ("POST", "/api/requests/{id}/withdraw"),
    ("GET", "/api/runs"),
    ("GET", "/api/runs/{id}"),
    ("GET", "/api/runs/{id}/log"),
    ("GET", "/api/runs/{id}/transcript"),
    ("GET", "/api/activity"),
    ("POST", "/api/runs/{id}/stop"),
    ("POST", "/api/runs/{id}/messages"),
    ("GET", "/api/dispatcher"),
    ("POST", "/api/harnesses/{id}/resume"),
    ("GET", "/api/lead/inbox"),
    ("POST", "/api/lead/inbox/ack"),
    ("GET", "/api/lead/wait"),
    ("POST", "/api/lead/session"),
    ("GET", "/api/lead/spec"),
    ("POST", "/api/cards/{id}/deliveries"),
    ("GET", "/api/deliverables"),
    ("POST", "/api/deliverables/{id}/ticket"),
    ("GET", "/api/deliverables/{id}/file"),
    ("GET", "/api/home"),
    ("GET", "/api/logbook"),
    ("GET", "/api/notes"),
    ("POST", "/api/notes"),
    ("POST", "/api/notes/{id}/card"),
    ("POST", "/api/notes/{id}/discard"),
    ("POST", "/api/mentions/read"),
];

pub(crate) fn api_router() -> OpenApiRouter<ServerState> {
    OpenApiRouter::new()
        .routes(routes!(health::health))
        .routes(routes!(health::whoami))
        .routes(routes!(session::exchange, session::sign_out))
        .routes(routes!(session::code))
        .routes(routes!(events::list))
        .routes(routes!(events::families))
        .routes(routes!(events::stream))
        .routes(routes!(projects::list, projects::create))
        .routes(routes!(projects::get, projects::update))
        .routes(routes!(projects::archive))
        .routes(routes!(projects::unarchive))
        .routes(routes!(projects::link, projects::unlink))
        .routes(routes!(projects::spec, projects::save_spec))
        .routes(routes!(projects::spec_versions))
        .routes(routes!(projects::spec_version))
        .routes(routes!(projects::repos, projects::add_repo))
        .routes(routes!(projects::update_repo, projects::remove_repo))
        .routes(routes!(setup::state))
        .routes(routes!(ops::config))
        .routes(routes!(ops::harnesses))
        .routes(routes!(ops::incidents))
        .routes(routes!(ops::consumption))
        .routes(routes!(ops::performance))
        .routes(routes!(ops::diagnostic))
        .routes(routes!(roles::list))
        .routes(routes!(roles::save))
        .routes(routes!(settings::get))
        .routes(routes!(settings::set))
        .routes(routes!(cards::list, cards::create))
        .routes(routes!(cards::get, cards::update))
        .routes(routes!(cards::move_card))
        .routes(routes!(cards::take))
        .routes(routes!(cards::review))
        .routes(routes!(cards::freeze))
        .routes(routes!(cards::unfreeze))
        .routes(routes!(cards::relaunch))
        .routes(routes!(cards::archive))
        .routes(routes!(cards::proposal))
        .routes(routes!(cards::comments, cards::post_comment))
        .routes(routes!(cards::why))
        .routes(routes!(changes::list))
        .routes(routes!(changes::file))
        .routes(routes!(cards::runs))
        .routes(routes!(cards::requests, cards::ask))
        .routes(routes!(cards::gesture))
        .routes(routes!(requests::list))
        .routes(routes!(requests::get))
        .routes(routes!(requests::answer))
        .routes(routes!(requests::applied))
        .routes(routes!(requests::withdraw))
        .routes(routes!(runs::list))
        .routes(routes!(runs::get))
        .routes(routes!(runs::log))
        .routes(routes!(runs::transcript))
        .routes(routes!(runs::activity))
        .routes(routes!(runs::stop))
        .routes(routes!(runs::message))
        .routes(routes!(dispatcher::status))
        .routes(routes!(dispatcher::resume_harness))
        .routes(routes!(lead::inbox))
        .routes(routes!(lead::ack))
        .routes(routes!(lead::wait))
        .routes(routes!(lead::session))
        .routes(routes!(lead::spec))
        .routes(routes!(deliveries::deliver))
        .routes(routes!(deliveries::list))
        .routes(routes!(deliveries::ticket))
        .routes(routes!(deliveries::file))
        .routes(routes!(home::home))
        .routes(routes!(home::logbook))
        .routes(routes!(notes::list, notes::add))
        .routes(routes!(notes::promote))
        .routes(routes!(notes::discard))
        .routes(routes!(home::read_mentions))
}
