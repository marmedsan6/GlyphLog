-- PostgreSQL no permite quitar valores de un ENUM. Sin usar no molestan, así que se quedan;
-- lo que no se puede es volver atrás con series o películas guardadas: se perderían.
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM entries WHERE type::text IN ('series', 'movie')) THEN
        RAISE EXCEPTION 'Hay series o películas guardadas: la versión anterior no sabría leerlas';
    END IF;
END $$;
