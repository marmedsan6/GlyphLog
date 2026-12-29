-- El binario bloquea esta bajada porque elimina toda la colección.
DROP TABLE public.ai_calls, public.ai_usage, public.chat_messages,
    public.conversations, public.device_tokens, public.entries,
    public.progress_events, public.users;
DROP TYPE public.entry_status, public.entry_type, public.progress_event_type, public.progress_unit;
DROP EXTENSION pg_trgm;
