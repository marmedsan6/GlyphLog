import { test, expect } from '@playwright/test';
import { ChatPage } from '../../page-objects/ChatPage';
import { createTestUserAndLogin } from '../../utils/auth-helper';
import { mockChatWithConversation } from '../../fixtures/llm-mocks';
import { mockConversationsApi, type MockConversation } from '../../fixtures/api-mocks';

/**
 * Acceptance tests del historial de conversaciones de GlyphAI (issue #47).
 *
 * Cubre: listar conversaciones en la sidebar, abrir una y ver sus mensajes
 * persistidos, crear una conversación nueva al enviar el primer mensaje,
 * volver a la pantalla de bienvenida con "Nueva conversación" y eliminar una
 * conversación con diálogo de confirmación.
 *
 * El estado de conversaciones se mantém mutable en memoria (array compartido
 * entre el mock de lista/detalle/borrado y el test).
 */

const NOW = '2026-08-18T12:00:00Z';

function makeConversation(id: string, title: string, withMessages = false): MockConversation {
  return {
    id,
    title,
    created_at: NOW,
    updated_at: NOW,
    messages: withMessages
      ? [
          {
            id: `${id}-m1`,
            role: 'user',
            content: 'Recomiéndame un anime de ciencia ficción',
            created_at: NOW,
          },
          {
            id: `${id}-m2`,
            role: 'assistant',
            content: 'Te recomiendo Steins;Gate.',
            created_at: NOW,
          },
        ]
      : [],
  };
}

test.describe('GlyphAI Chat — historial de conversaciones', () => {
  test('should list conversations in the sidebar and show persisted messages when selected', async ({
    page,
  }) => {
    // ARRANGE
    await createTestUserAndLogin(page);
    const conversations = [makeConversation('conv-1', 'Anime de ciencia ficción', true)];
    await mockConversationsApi(page, conversations);

    const chatPage = new ChatPage(page);
    await chatPage.navigate();

    // ASSERT — la conversación aparece en la sidebar
    await expect(chatPage.conversationItem('Anime de ciencia ficción')).toBeVisible();

    // ACT — seleccionar la conversación
    await chatPage.conversationItem('Anime de ciencia ficción').click();

    // ASSERT — se cargan los mensajes persistidos (mock de GET /conversations/{id})
    await expect(page.getByText('Recomiéndame un anime de ciencia ficción')).toBeVisible();
    await expect(page.getByText('Te recomiendo Steins;Gate.')).toBeVisible();
  });

  test('should create a new conversation when sending the first message and list it in the sidebar', async ({
    page,
  }) => {
    // ARRANGE — lista vacía; al enviar el primer mensaje el "backend" crea la conversación
    await createTestUserAndLogin(page);
    const conversations: MockConversation[] = [];
    await mockConversationsApi(page, conversations);
    await mockChatWithConversation(page, 'conv-new', () => {
      conversations.push(makeConversation('conv-new', 'Hola e2e'));
    });

    const chatPage = new ChatPage(page);
    await chatPage.navigate();

    // ASSERT — sidebar vacía al inicio
    await expect(page.getByText('Aún no tienes conversaciones.')).toBeVisible();

    // ACT — enviar el primer mensaje
    await chatPage.sendMessage('Hola e2e');

    // ASSERT — respuesta del asistente (stream mockeado)
    await expect(page.getByText(/soy GlyphAI, tu asistente/)).toBeVisible();

    // ASSERT — la nueva conversación aparece en la sidebar (query invalidada)
    await expect(chatPage.conversationItem('Hola e2e')).toBeVisible();
  });

  test('should reset to the welcome screen when clicking Nueva conversación', async ({ page }) => {
    // ARRANGE
    await createTestUserAndLogin(page);
    const conversations = [makeConversation('conv-1', 'Chat previo', true)];
    await mockConversationsApi(page, conversations);

    const chatPage = new ChatPage(page);
    await chatPage.navigate();
    await chatPage.conversationItem('Chat previo').click();
    await expect(page.getByText('Recomiéndame un anime de ciencia ficción')).toBeVisible();

    // ACT
    await chatPage.newConversationButton.click();

    // ASSERT — vuelve la pantalla de bienvenida
    await expect(chatPage.welcomeHeading).toBeVisible();
  });

  test('should delete a conversation after confirming in the dialog', async ({ page }) => {
    // ARRANGE
    await createTestUserAndLogin(page);
    const conversations = [makeConversation('conv-1', 'Chat a borrar')];
    await mockConversationsApi(page, conversations);

    const chatPage = new ChatPage(page);
    await chatPage.navigate();
    await expect(chatPage.conversationItem('Chat a borrar')).toBeVisible();

    // ACT — abrir el diálogo de confirmación y confirmar
    await chatPage.deleteConversationButton('Chat a borrar').click();
    await expect(chatPage.deleteConfirmDialog).toBeVisible();
    await expect(
      page.getByText('¿Eliminar esta conversación?', { exact: true })
    ).toBeVisible();
    await chatPage.confirmDeleteButton.click();

    // ASSERT — la conversación desaparece de la sidebar (DELETE mockeado → 204)
    await expect(chatPage.conversationItem('Chat a borrar')).toHaveCount(0);
    await expect(page.getByText('Aún no tienes conversaciones.')).toBeVisible();
    expect(conversations).toHaveLength(0);
  });
});
