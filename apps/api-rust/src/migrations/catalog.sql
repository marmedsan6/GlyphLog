-- Referencia generada en PostgreSQL 15 tras aplicar SOLO 0001 en una BD vacía:
-- PGOPTIONS='-c search_path=public' psql -XAt -f src/migrations/catalog.sql > src/migrations/baseline.txt
WITH tables AS (
    SELECT oid, relname, relkind, relpersistence
    FROM pg_class
    WHERE relnamespace = 'public'::regnamespace AND relkind IN ('r', 'p')
      AND relname NOT IN ('alembic_version', '_sqlx_migrations')
), objects AS (
    SELECT format('tabla %I %s %s', relname, relkind, relpersistence) AS definition
    FROM tables
    UNION ALL
    SELECT format('columna %I.%I %s %s %s', t.relname, a.attname,
                  format_type(a.atttypid, a.atttypmod),
                  CASE WHEN a.attnotnull THEN 'NOT NULL' ELSE 'NULL' END,
                  coalesce(pg_get_expr(d.adbin, d.adrelid), 'sin valor por defecto'))
    FROM tables t JOIN pg_attribute a ON a.attrelid = t.oid
    LEFT JOIN pg_attrdef d ON d.adrelid = t.oid AND d.adnum = a.attnum
    WHERE a.attnum > 0 AND NOT a.attisdropped
    UNION ALL
    SELECT format('restricción %I.%I %s', t.relname, c.conname,
                  -- Al restaurar un dump, PG 15 mueve el cast a text[] a cada
                  -- literal del IN. Conservamos todos los valores y su orden.
                  CASE WHEN c.conname IN ('ck_entries_season_valid', 'ck_entries_external_source_valid') THEN
                      regexp_replace(
                          replace(replace(pg_get_constraintdef(c.oid), '((ARRAY[', '(ARRAY['), '])::text[]', ']'),
                          $$\(('[a-z]+'::character varying)\)::text$$, '\1', 'g')
                  ELSE pg_get_constraintdef(c.oid) END)
    FROM tables t JOIN pg_constraint c ON c.conrelid = t.oid
    UNION ALL
    SELECT format('índice %I %s %s', t.relname, pg_get_indexdef(i.indexrelid), i.indisvalid)
    FROM tables t JOIN pg_index i ON i.indrelid = t.oid
    UNION ALL
    SELECT format('enum %I %s', t.typname, array_agg(e.enumlabel ORDER BY e.enumsortorder))
    FROM pg_type t JOIN pg_enum e ON e.enumtypid = t.oid
    WHERE t.typnamespace = 'public'::regnamespace
    GROUP BY t.typname
    UNION ALL
    SELECT format('extensión %I', extname) FROM pg_extension
    WHERE extname = 'pg_trgm' AND extnamespace = 'public'::regnamespace
)
SELECT definition FROM objects ORDER BY definition COLLATE "C";
