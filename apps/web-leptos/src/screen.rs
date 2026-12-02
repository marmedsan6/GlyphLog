use leptos::{leptos_dom::helpers::window_event_listener, prelude::*, task::spawn_local};
use wasm_bindgen::JsValue;
use web_sys::{Storage, UrlSearchParams};

use crate::api::{self, ApiError, Entry, Page};

const TYPES: [(&str, &str); 4] = [
    ("all", "Todos"),
    ("anime", "Anime"),
    ("manga", "Manga"),
    ("game", "Juego"),
];
const ORDERS: [(&str, &str); 6] = [
    ("created_at:desc", "Más reciente"),
    ("created_at:asc", "Más antiguo"),
    ("title:asc", "Título A-Z"),
    ("title:desc", "Título Z-A"),
    ("rating:desc", "Mejor valorado"),
    ("rating:asc", "Peor valorado"),
];
const BUTTON: &str = "rounded-[2px] border bg-background px-3 py-1.5 font-mono text-sm text-foreground focus-visible:outline focus-visible:outline-2 focus-visible:outline-ring disabled:opacity-50";
const GRID: &str = "grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4";

fn browser_error(error: JsValue) -> String {
    let reason = error.as_string().unwrap_or_else(|| format!("{error:?}"));
    format!("No se pudo acceder al navegador: {reason}")
}

fn storage() -> Result<Storage, String> {
    window()
        .session_storage()
        .map_err(browser_error)?
        .ok_or_else(|| "El navegador no permite usar el almacenamiento de sesión.".into())
}

fn read_url() -> Result<String, String> {
    window().location().search().map_err(browser_error)
}

fn params(query: &str) -> Result<UrlSearchParams, String> {
    UrlSearchParams::new_with_str(query).map_err(browser_error)
}

fn api_query(query: &str) -> Result<String, String> {
    let input = params(query)?;
    let output = params("sort_by=created_at&sort_order=desc&page=1&limit=15")?;
    for key in ["type", "search", "sort_by", "sort_order", "page"] {
        if let Some(value) = input.get(key) {
            let value = value.trim();
            if !value.is_empty() && !(key == "type" && value == "all") {
                output.set(key, value);
            }
        }
    }
    Ok(String::from(output.to_string()))
}

#[derive(Clone, Copy)]
struct CollectionUrl {
    query: RwSignal<String>,
    error: RwSignal<Option<String>>,
}

impl CollectionUrl {
    fn update(self, edit: impl FnOnce(UrlSearchParams)) {
        let result = (|| {
            let next = params(&self.query.get_untracked())?;
            edit(next.clone());
            let target = format!("?{}", next.to_string());
            // El historial es la fuente de verdad: permite recargar o volver con Atrás.
            window()
                .history()
                .and_then(|history| history.push_state_with_url(&JsValue::NULL, "", Some(&target)))
                .map_err(browser_error)?;
            self.query.set(target);
            Ok(())
        })();
        self.error.set(result.err());
    }
}

#[component]
pub fn App() -> impl IntoView {
    let session = storage().and_then(|store| store.get_item(api::TOKEN_KEY).map_err(browser_error));
    let (token, startup_error) = match session {
        Ok(token) => (token, None),
        Err(error) => (None, Some(error)),
    };
    let token = RwSignal::new(token);
    let session_notice = RwSignal::new(startup_error);
    view! {
        <main class="container mx-auto px-4 py-8">
            {move || match token.get() {
                Some(jwt) => view! { <Collection jwt token session_notice /> }.into_any(),
                None => view! { <Login token session_notice /> }.into_any(),
            }}
        </main>
    }
}

#[component]
fn Login(
    token: RwSignal<Option<String>>,
    session_notice: RwSignal<Option<String>>,
) -> impl IntoView {
    let email = NodeRef::<leptos::html::Input>::new();
    let password = NodeRef::<leptos::html::Input>::new();
    let pending = RwSignal::new(false);
    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if pending.get_untracked() {
            return;
        }
        let (Some(email), Some(password)) = (email.get_untracked(), password.get_untracked())
        else {
            session_notice.set(Some("No se pudo leer el formulario.".into()));
            return;
        };
        let credentials = (email.value(), password.value());
        pending.set(true);
        session_notice.set(None);
        spawn_local(async move {
            let result = match api::login(credentials.0, credentials.1).await {
                Ok(jwt) => storage().and_then(|store| {
                    store
                        .set_item(api::TOKEN_KEY, &jwt)
                        .map_err(browser_error)?;
                    Ok(jwt)
                }),
                Err(ApiError::Unauthorized) => Err("Correo o contraseña incorrectos.".into()),
                Err(ApiError::Request(error)) => Err(format!("No se pudo iniciar sesión: {error}")),
            };
            pending.set(false);
            match result {
                Ok(jwt) => token.set(Some(jwt)),
                Err(error) => session_notice.set(Some(error)),
            }
        });
    };
    view! {
        <h1 class="font-serif text-4xl font-semibold">"Iniciar sesión"</h1>
        <form class="mt-4 grid max-w-sm gap-3" on:submit=submit>
            <label for="email">"Correo electrónico"</label>
            <input id="email" type="email" autocomplete="username" required node_ref=email class=BUTTON />
            <label for="password">"Contraseña"</label>
            <input id="password" type="password" autocomplete="current-password" required node_ref=password class=BUTTON />
            {move || session_notice.get().map(|message| view! { <p role="alert">{message}</p> })}
            <button type="submit" class=BUTTON disabled=move || pending.get()>
                {move || if pending.get() { "Iniciando sesión…" } else { "Iniciar sesión" }}
            </button>
        </form>
    }
}

#[component]
fn Collection(
    jwt: String,
    token: RwSignal<Option<String>>,
    session_notice: RwSignal<Option<String>>,
) -> impl IntoView {
    let query = RwSignal::new(String::new());
    let error = RwSignal::new(None);
    let url = CollectionUrl { query, error };
    let sync_url = move || match read_url() {
        Ok(value) => {
            query.set(value);
            error.set(None);
        }
        Err(message) => error.set(Some(message)),
    };
    sync_url();
    let listener = window_event_listener(leptos::ev::popstate, move |_| sync_url());
    on_cleanup(move || listener.remove());
    let retry = RwSignal::new(0_u32);
    let data = LocalResource::new(move || {
        retry.track();
        let query = api_query(&query.get());
        let jwt = jwt.clone();
        async move {
            match api::entries(query?, &jwt).await {
                Ok(page) => Ok(page),
                Err(ApiError::Unauthorized) => {
                    storage()?
                        .remove_item(api::TOKEN_KEY)
                        .map_err(browser_error)?;
                    session_notice.set(Some(
                        "Tu sesión ha expirado. Vuelve a iniciar sesión.".into(),
                    ));
                    token.set(None);
                    Err("Sesión expirada.".into())
                }
                Err(ApiError::Request(error)) => Err(error),
            }
        }
    });
    let search = Memo::new(move |_| query_value(url, "search").unwrap_or_default());
    let search_input = RwSignal::new(String::new());
    Effect::new(move |_| search_input.set(search.get()));
    let submit_search = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let value = search_input.get_untracked();
        let value = value.trim();
        if !value.is_empty() {
            url.update(|next| {
                // La búsqueda global de React comienza una consulta nueva, no refina los filtros.
                for key in ["type", "sort_by", "sort_order", "page"] {
                    next.delete(key);
                }
                next.set("search", value);
            });
        }
    };
    view! {
        <div class="space-y-6">
            <form role="search" class="flex flex-wrap gap-2" on:submit=submit_search>
                <label for="collection-search" class="sr-only">"Buscar en la colección"</label>
                <input id="collection-search" type="search" placeholder="Buscar en mi colección..."
                    class=BUTTON prop:value=move || search_input.get()
                    on:input=move |ev| search_input.set(event_target_value(&ev)) />
                <button type="submit" class=BUTTON>"Buscar"</button>
            </form>
            <div class="border-b-2 pb-4">
                <h1 class="font-serif text-4xl font-semibold leading-tight">"Mi Colección"</h1>
                <p class="mt-1 font-mono text-sm">
                    {move || {
                        let total = data.get().and_then(Result::ok).map_or(0, |page| page.total);
                        let noun = if total == 1 { "entrada archivada" } else { "entradas archivadas" };
                        format!("{total} {noun}")
                    }}
                </p>
            </div>
            <Filters url />
            <Show when=move || !search.get().is_empty()>
                <div class="flex flex-wrap items-center justify-between gap-2 rounded-lg border bg-accent p-3 text-sm">
                    <p>"Resultados de búsqueda para «"<strong>{move || search.get()}</strong>"»"</p>
                    <button type="button" class=BUTTON on:click=move |_| url.update(|next| {
                        next.delete("search");
                        next.set("page", "1");
                    })>"Limpiar búsqueda"</button>
                </div>
            </Show>
            {move || error.get().map(|message| view! { <p role="alert">{message}</p> })}
            <section aria-label="Resultados de la colección"
                aria-busy=move || if data.get().is_none() { "true" } else { "false" }>
                {move || match data.get() {
                    None => view! { <Loading /> }.into_any(),
                    Some(Err(message)) => view! {
                        <div class="space-y-3 rounded-lg border p-8 text-center">
                            <p role="alert">"No se pudo cargar tu colección. Inténtalo de nuevo. " {message}</p>
                            <button type="button" class=BUTTON on:click=move |_| retry.update(|n| *n += 1)>"Reintentar"</button>
                        </div>
                    }.into_any(),
                    Some(Ok(page)) if page.entries.is_empty() => view! {
                        <p role="status" class="rounded-[2px] border-2 border-dashed p-8 text-center font-serif text-lg">
                            "Aún no tienes entradas en tu colección."
                        </p>
                    }.into_any(),
                    Some(Ok(page)) => view! { <Results page url /> }.into_any(),
                }}
            </section>
        </div>
    }
}

fn query_value(url: CollectionUrl, key: &str) -> Option<String> {
    match params(&url.query.get()) {
        Ok(params) => params.get(key),
        Err(error) => {
            leptos::logging::error!("{error}");
            None
        }
    }
}

#[component]
fn Filters(url: CollectionUrl) -> impl IntoView {
    let order = move || {
        format!(
            "{}:{}",
            query_value(url, "sort_by").unwrap_or_else(|| "created_at".into()),
            query_value(url, "sort_order").unwrap_or_else(|| "desc".into()),
        )
    };
    view! {
        <div class="flex flex-col gap-4 sm:flex-row sm:items-center sm:justify-between">
            <div role="group" aria-label="Filtrar por tipo" class="flex flex-wrap gap-2">
                {TYPES.into_iter().map(|(value, label)| {
                    let active = move || query_value(url, "type").as_deref().unwrap_or("all") == value;
                    view! {
                        <button type="button" class=BUTTON
                            class:underline=active aria-pressed=move || if active() { "true" } else { "false" }
                            on:click=move |_| url.update(|next| {
                                if value == "all" { next.delete("type"); } else { next.set("type", value); }
                                next.set("page", "1");
                            })>
                            {label}
                        </button>
                    }
                }).collect_view()}
            </div>
            <label class="flex items-center gap-2">
                "Ordenar por:"
                <select class=BUTTON on:change=move |ev| {
                    let value = event_target_value(&ev);
                    if let Some((field, direction)) = value.split_once(':') {
                        url.update(|next| {
                            next.set("sort_by", field);
                            next.set("sort_order", direction);
                            next.set("page", "1");
                        });
                    }
                }>
                    {ORDERS.into_iter().map(|(value, label)| {
                        view! { <option value=value prop:selected=move || order() == value>{label}</option> }
                    }).collect_view()}
                </select>
            </label>
        </div>
    }
}

#[component]
fn Loading() -> impl IntoView {
    view! {
        <p role="status" class="sr-only">"Cargando colección…"</p>
        <div class=GRID aria-hidden="true">
            {(0..8).map(|_| view! {
                <div class="overflow-hidden rounded-lg border bg-card">
                    <div class="aspect-[3/4] animate-pulse bg-muted"></div>
                    <div class="space-y-3 p-3">
                        <div class="h-4 w-16 animate-pulse rounded-[2px] bg-muted"></div>
                        <div class="h-5 w-3/4 animate-pulse rounded-[2px] bg-muted"></div>
                    </div>
                </div>
            }).collect_view()}
        </div>
    }
}

#[component]
fn Results(page: Page, url: CollectionUrl) -> impl IntoView {
    let current = page.page;
    let last = page.total_pages;
    let first_page = current <= 1;
    let last_page = current >= last;
    let paginate = move |page: i64| url.update(|next| next.set("page", &page.to_string()));
    view! {
        <div class=GRID>
            <For each=move || page.entries.clone() key=|entry| entry.id.clone()
                children=move |entry| view! { <EntryCard entry /> } />
        </div>
        {(last > 1).then(|| view! {
            <nav aria-label="Paginación de colección" class="mt-6 flex flex-wrap items-center justify-center gap-2">
                <button type="button" class=BUTTON disabled=first_page on:click=move |_| paginate(current - 1)>"Anterior"</button>
                {crate::visible_pages(current, last).map(|page| view! {
                    <button type="button" class=BUTTON class:underline=page == current
                        aria-current=(page == current).then_some("page")
                        on:click=move |_| paginate(page)>{page}</button>
                }).collect_view()}
                <button type="button" class=BUTTON disabled=last_page on:click=move |_| paginate(current + 1)>"Siguiente"</button>
            </nav>
        })}
    }
}

#[component]
fn EntryCard(entry: Entry) -> impl IntoView {
    let type_label = TYPES
        .iter()
        .find(|(kind, _)| *kind == entry.kind)
        .map_or(entry.kind.as_str(), |(_, label)| label)
        .to_owned();
    let status = match entry.status.as_str() {
        "watching" => {
            if entry.kind == "game" {
                "Jugando"
            } else if entry.kind == "manga" {
                "Leyendo"
            } else {
                "Viendo"
            }
        }
        "completed" => "Completado",
        "on_hold" => "En pausa",
        "dropped" => "Abandonado",
        "plan_to_watch" => "Pendiente",
        other => other,
    }
    .to_owned();
    let progress = entry.current_progress.map(|current| {
        let unit = match entry.progress_unit.as_deref() {
            Some("episodes") => "episodios",
            Some("chapters") => "capítulos",
            Some("volumes") => "volúmenes",
            Some("hours") => "h",
            Some("minutes") => "min",
            Some("percentage") => "%",
            _ => "",
        };
        match entry.progress_total {
            Some(total) => format!("{current}/{total} {unit}"),
            None => format!("{current} {unit}"),
        }
    });
    let title = entry.title;
    let cover = entry.cover_image.filter(|url| !url.is_empty()).map(|url| {
        if url.starts_with('/') || url.starts_with("https://") || url.starts_with("http://") {
            url
        } else {
            format!("/{url}")
        }
    });
    view! {
        <article class="relative h-full rounded-lg border bg-card text-card-foreground shadow-offset">
            <div class="card-tape" aria-hidden="true"></div>
            <div class="relative aspect-[3/4] overflow-hidden bg-muted">
                {match cover {
                    Some(url) => view! {
                        <img src=url alt=format!("Portada de {title}") loading="lazy" decoding="async"
                            class="absolute inset-0 h-full w-full object-cover" />
                    }.into_any(),
                    None => view! {
                        <span class="absolute inset-0 grid place-items-center bg-gradient-to-br from-stone-200 to-stone-400 font-mono text-xs uppercase text-stone-900">
                            "Sin imagen"
                        </span>
                    }.into_any(),
                }}
                <div class="pointer-events-none absolute inset-x-0 bottom-0 h-2/5 bg-gradient-to-t from-black/90 to-transparent"></div>
                <span class="absolute right-3 top-3 rounded-sm border bg-card px-2 py-1 font-mono text-xs">{status}</span>
                <h2 class="absolute inset-x-3 bottom-3 line-clamp-2 font-serif text-lg font-semibold leading-tight text-white">{title}</h2>
            </div>
            <div class="space-y-3 p-3">
                <div class="flex justify-between font-mono text-xs">
                    <span class="rounded-sm border px-1.5 uppercase">{type_label}</span>
                    {entry.rating.map(|rating| view! { <span aria-label=format!("Valoración: {rating}")>{format!("★ {rating}")}</span> })}
                </div>
                {progress.map(|progress| view! { <p class="font-mono text-xs">{progress}</p> })}
            </div>
        </article>
    }
}
