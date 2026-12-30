-- Series y películas (etapa 5). Solo añade valores: la API anterior sigue funcionando
-- mientras se despliega la nueva. PostgreSQL no deja usar un valor nuevo de un ENUM en la
-- misma transacción que lo crea, así que las reglas que los nombran van en la 0008.
ALTER TYPE entry_type ADD VALUE IF NOT EXISTS 'series';
ALTER TYPE entry_type ADD VALUE IF NOT EXISTS 'movie';
ALTER TYPE progress_unit ADD VALUE IF NOT EXISTS 'views';
