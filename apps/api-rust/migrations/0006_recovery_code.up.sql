-- Código de recuperación (SPEC-recuperacion-cuenta.md, fase 2).
--
-- El código en claro se enseña una sola vez y no se guarda: aquí queda su SHA-256.
-- Basta un hash rápido porque el código son 140 bits de azar, no algo que una
-- persona elige. NULL significa que la cuenta todavía no tiene código.
ALTER TABLE users ADD COLUMN recovery_code_hash bytea;
