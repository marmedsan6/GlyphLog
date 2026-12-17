"""add season and external ref to entries

Revision ID: e7b3d5f9a2c4
Revises: d1f3a5b7c9e2
Create Date: 2026-12-17 10:00:00.000000

Guarda en cada entrada la temporada de emisión de AniList (solo anime) y el id
del catálogo del que procede (AniList o IGDB). Se usan VARCHAR + CHECK en lugar
de un ENUM de PostgreSQL para que la bajada sea trivial. Las filas existentes
quedan con NULL: la migración no consulta ningún catálogo.
"""
from typing import Sequence, Union

import sqlalchemy as sa

from alembic import op

# revision identifiers, used by Alembic.
revision: str = 'e7b3d5f9a2c4'
down_revision: Union[str, None] = 'd1f3a5b7c9e2'
branch_labels: Union[str, Sequence[str], None] = None
depends_on: Union[str, Sequence[str], None] = None


def upgrade() -> None:
    op.add_column('entries', sa.Column('season', sa.String(length=6), nullable=True))
    op.add_column('entries', sa.Column('external_source', sa.String(length=10), nullable=True))
    op.add_column('entries', sa.Column('external_id', sa.String(length=32), nullable=True))
    op.create_check_constraint(
        'ck_entries_season_valid',
        'entries',
        "season IS NULL OR season IN ('winter', 'spring', 'summer', 'fall')",
    )
    op.create_check_constraint(
        'ck_entries_season_only_anime',
        'entries',
        "season IS NULL OR type = 'anime'",
    )
    op.create_check_constraint(
        'ck_entries_external_source_valid',
        'entries',
        "external_source IS NULL OR external_source IN ('anilist', 'igdb')",
    )
    op.create_check_constraint(
        'ck_entries_external_ref_pair',
        'entries',
        '(external_source IS NULL) = (external_id IS NULL)',
    )


def downgrade() -> None:
    op.drop_constraint('ck_entries_external_ref_pair', 'entries', type_='check')
    op.drop_constraint('ck_entries_external_source_valid', 'entries', type_='check')
    op.drop_constraint('ck_entries_season_only_anime', 'entries', type_='check')
    op.drop_constraint('ck_entries_season_valid', 'entries', type_='check')
    op.drop_column('entries', 'external_id')
    op.drop_column('entries', 'external_source')
    op.drop_column('entries', 'season')
