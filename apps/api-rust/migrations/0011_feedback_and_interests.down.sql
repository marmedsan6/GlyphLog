-- Se pierden los mensajes del buzón y lo que cada persona había apagado.
DROP TABLE feedback;
ALTER TABLE users DROP COLUMN hidden_types;
