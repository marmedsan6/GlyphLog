"""add scope to device tokens

Revision ID: c4e8a2f1b9d3
Revises: b7e2c4d6f8a1
Create Date: 2026-12-16 00:00:00.000000

Distingue los tokens de la extensión ('companion', permisos mínimos) de los
tokens de asistente ('assistant') que usa el servidor MCP para que el chat del
usuario (Claude, Codex…) gestione su colección. Los tokens existentes quedan
como 'companion'.
"""
from typing import Sequence, Union

from alembic import op
import sqlalchemy as sa


# revision identifiers, used by Alembic.
revision: str = 'c4e8a2f1b9d3'
down_revision: Union[str, None] = 'b7e2c4d6f8a1'
branch_labels: Union[str, Sequence[str], None] = None
depends_on: Union[str, Sequence[str], None] = None


def upgrade() -> None:
    op.add_column(
        'device_tokens',
        sa.Column('scope', sa.String(length=20), nullable=False, server_default='companion'),
    )


def downgrade() -> None:
    op.drop_column('device_tokens', 'scope')
