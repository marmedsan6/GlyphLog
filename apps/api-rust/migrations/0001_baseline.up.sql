-- Esquema de GlyphLog en la revisión f8c4e6a1b3d5 de Alembic (PostgreSQL 15).

CREATE EXTENSION IF NOT EXISTS pg_trgm WITH SCHEMA public;

COMMENT ON EXTENSION pg_trgm IS 'text similarity measurement and index searching based on trigrams';

CREATE TYPE public.entry_status AS ENUM (
    'watching',
    'completed',
    'on_hold',
    'dropped',
    'plan_to_watch'
);

CREATE TYPE public.entry_type AS ENUM (
    'anime',
    'manga',
    'game'
);

CREATE TYPE public.progress_event_type AS ENUM (
    'update',
    'reset'
);

CREATE TYPE public.progress_unit AS ENUM (
    'episodes',
    'chapters',
    'volumes',
    'minutes',
    'percentage',
    'hours'
);

CREATE TABLE public.ai_calls (
    id uuid NOT NULL,
    user_id uuid,
    kind character varying(30) NOT NULL,
    model character varying NOT NULL,
    input_tokens bigint NOT NULL,
    output_tokens bigint NOT NULL,
    cost_usd numeric NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL
);

CREATE TABLE public.ai_usage (
    id uuid NOT NULL,
    user_id uuid NOT NULL,
    kind character varying(30) NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL
);

CREATE TABLE public.chat_messages (
    id uuid NOT NULL,
    conversation_id uuid NOT NULL,
    role character varying(10) NOT NULL,
    content text NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    metadata json
);

CREATE TABLE public.conversations (
    id uuid NOT NULL,
    user_id uuid NOT NULL,
    title character varying(255) NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL
);

CREATE TABLE public.device_tokens (
    id uuid NOT NULL,
    user_id uuid NOT NULL,
    device_name character varying(50) NOT NULL,
    token_hash character varying(64) NOT NULL,
    last_used_at timestamp with time zone,
    expires_at timestamp with time zone NOT NULL,
    is_revoked boolean NOT NULL,
    pairing_code character varying(10),
    pairing_expires_at timestamp with time zone,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    scope character varying(20) DEFAULT 'companion'::character varying NOT NULL
);

CREATE TABLE public.entries (
    id uuid NOT NULL,
    user_id uuid NOT NULL,
    title character varying(500) NOT NULL,
    type public.entry_type NOT NULL,
    status public.entry_status NOT NULL,
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    rating numeric(3,1),
    year integer,
    notes text,
    cover_image character varying(500),
    progress_unit public.progress_unit,
    progress_total numeric(10,2),
    current_progress numeric(10,2),
    genres json,
    season character varying(6),
    external_source character varying(10),
    external_id character varying(32),
    CONSTRAINT ck_entries_current_progress_ge_zero CHECK (((current_progress IS NULL) OR (current_progress >= (0)::numeric))),
    CONSTRAINT ck_entries_external_ref_pair CHECK (((external_source IS NULL) = (external_id IS NULL))),
    CONSTRAINT ck_entries_external_source_valid CHECK (external_source IS NULL OR external_source IN ('anilist', 'igdb')),
    CONSTRAINT ck_entries_progress_lte_total CHECK (((progress_total IS NULL) OR (current_progress IS NULL) OR (current_progress <= (progress_total)::numeric))),
    CONSTRAINT ck_entries_progress_total_ge_zero CHECK (((progress_total IS NULL) OR (progress_total >= (0)::numeric))),
    CONSTRAINT ck_entries_season_only_anime CHECK (((season IS NULL) OR (type = 'anime'::public.entry_type))),
    CONSTRAINT ck_entries_season_valid CHECK (season IS NULL OR season IN ('winter', 'spring', 'summer', 'fall'))
);

CREATE TABLE public.progress_events (
    id uuid NOT NULL,
    entry_id uuid NOT NULL,
    previous_value numeric(10,2),
    current_value numeric(10,2) NOT NULL,
    unit public.progress_unit NOT NULL,
    recorded_at timestamp with time zone DEFAULT now() NOT NULL,
    note text,
    source character varying(50) NOT NULL,
    event_type public.progress_event_type NOT NULL,
    user_id uuid
);

CREATE TABLE public.users (
    id uuid NOT NULL,
    email character varying(255) NOT NULL,
    hashed_password character varying(255),
    created_at timestamp with time zone DEFAULT now() NOT NULL,
    updated_at timestamp with time zone DEFAULT now() NOT NULL,
    provider character varying(20) DEFAULT 'local'::character varying NOT NULL,
    provider_id character varying(255),
    username character varying(20),
    avatar_filename character varying(255),
    bio character varying(500)
);

ALTER TABLE ONLY public.ai_calls
    ADD CONSTRAINT ai_calls_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.ai_usage
    ADD CONSTRAINT ai_usage_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.chat_messages
    ADD CONSTRAINT chat_messages_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.conversations
    ADD CONSTRAINT conversations_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.device_tokens
    ADD CONSTRAINT device_tokens_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.device_tokens
    ADD CONSTRAINT device_tokens_token_hash_key UNIQUE (token_hash);

ALTER TABLE ONLY public.entries
    ADD CONSTRAINT entries_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.progress_events
    ADD CONSTRAINT progress_events_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.users
    ADD CONSTRAINT users_pkey PRIMARY KEY (id);

CREATE INDEX ix_ai_calls_created_at ON public.ai_calls USING btree (created_at);

CREATE INDEX ix_ai_usage_user_id_created_at ON public.ai_usage USING btree (user_id, created_at);

CREATE INDEX ix_chat_messages_conversation_id ON public.chat_messages USING btree (conversation_id);

CREATE INDEX ix_conversations_user_id ON public.conversations USING btree (user_id);

CREATE UNIQUE INDEX ix_device_tokens_pairing_code ON public.device_tokens USING btree (pairing_code) WHERE (pairing_code IS NOT NULL);

CREATE INDEX ix_device_tokens_user_id ON public.device_tokens USING btree (user_id);

CREATE INDEX ix_entries_title_trigram ON public.entries USING gin (title public.gin_trgm_ops);

CREATE INDEX ix_entries_user_id ON public.entries USING btree (user_id);

CREATE INDEX ix_entries_user_id_created_at ON public.entries USING btree (user_id, created_at);

CREATE INDEX ix_entries_user_rating ON public.entries USING btree (user_id, rating) WHERE (rating IS NOT NULL);

CREATE INDEX ix_entries_user_title_lower ON public.entries USING btree (user_id, lower((title)::text));

CREATE INDEX ix_entries_user_type_created ON public.entries USING btree (user_id, type, created_at);

CREATE INDEX ix_progress_events_entry_id_recorded_at ON public.progress_events USING btree (entry_id, recorded_at);

CREATE UNIQUE INDEX ix_users_email ON public.users USING btree (email);

CREATE UNIQUE INDEX ix_users_provider_provider_id ON public.users USING btree (provider, provider_id) WHERE (provider_id IS NOT NULL);

CREATE UNIQUE INDEX ix_users_username_lower ON public.users USING btree (lower((username)::text));

CREATE UNIQUE INDEX uq_entries_user_title_type ON public.entries USING btree (user_id, title, type);

ALTER TABLE ONLY public.ai_calls
    ADD CONSTRAINT ai_calls_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.ai_usage
    ADD CONSTRAINT ai_usage_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.chat_messages
    ADD CONSTRAINT chat_messages_conversation_id_fkey FOREIGN KEY (conversation_id) REFERENCES public.conversations(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.conversations
    ADD CONSTRAINT conversations_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.device_tokens
    ADD CONSTRAINT device_tokens_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.entries
    ADD CONSTRAINT entries_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.progress_events
    ADD CONSTRAINT progress_events_entry_id_fkey FOREIGN KEY (entry_id) REFERENCES public.entries(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.progress_events
    ADD CONSTRAINT progress_events_user_id_fkey FOREIGN KEY (user_id) REFERENCES public.users(id) ON DELETE SET NULL;
