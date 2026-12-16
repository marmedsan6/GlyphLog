"""add ai usage

Revision ID: d1f3a5b7c9e2
Revises: c4e8a2f1b9d3
Create Date: 2026-12-16 12:00:00.000000

Registra cada petición de un usuario a GlyphAI (chat, recomendaciones,
Descubrir YouTube e importación) para aplicar un tope diario y que el gasto
en el proveedor del modelo no se dispare. Es independiente de las
conversaciones: borrarlas no devuelve cupo.
"""
from typing import Sequence, Union

from alembic import op
import sqlalchemy as sa


# revision identifiers, used by Alembic.
revision: str = 'd1f3a5b7c9e2'
down_revision: Union[str, None] = 'c4e8a2f1b9d3'
branch_labels: Union[str, Sequence[str], None] = None
depends_on: Union[str, Sequence[str], None] = None


def upgrade() -> None:
    op.create_table(
        'ai_usage',
        sa.Column('id', sa.Uuid(), nullable=False),
        sa.Column('user_id', sa.Uuid(), nullable=False),
        sa.Column('kind', sa.String(length=30), nullable=False),
        sa.Column(
            'created_at',
            sa.DateTime(timezone=True),
            server_default=sa.text('now()'),
            nullable=False,
        ),
        sa.ForeignKeyConstraint(['user_id'], ['users.id'], ondelete='CASCADE'),
        sa.PrimaryKeyConstraint('id'),
    )
    op.create_index('ix_ai_usage_user_id_created_at', 'ai_usage', ['user_id', 'created_at'])


def downgrade() -> None:
    op.drop_index('ix_ai_usage_user_id_created_at', table_name='ai_usage')
    op.drop_table('ai_usage')
