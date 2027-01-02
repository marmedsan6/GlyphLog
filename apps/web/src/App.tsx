import { lazy, Suspense, type ReactElement } from 'react'
import { Navigate, RouterProvider, createBrowserRouter } from 'react-router-dom'
import { ThemeProvider } from '@/components/shared/theme-provider'
import { QueryClientProvider } from '@tanstack/react-query'
import { ReactQueryDevtools } from '@tanstack/react-query-devtools'
import { Toaster } from '@/components/ui/toaster'
import { env } from '@/lib/env'
import { queryClient } from '@/lib/query-client'
import { ProtectedRoute } from '@/components/shared/protected-route'
import { AppLayout } from '@/components/shared/app-layout'
import { HomeFrame } from '@/pages/home/home-frame'

const HomePage = lazy(async () => ({ default: (await import('@/pages/home/home.page')).HomePage }))
const LoginPage = lazy(async () => ({
  default: (await import('@/pages/login/login.page')).LoginPage,
}))
const RegisterPage = lazy(async () => ({
  default: (await import('@/pages/register/register.page')).RegisterPage,
}))
const RecoverPage = lazy(async () => ({
  default: (await import('@/pages/recover/recover.page')).RecoverPage,
}))
const ConfirmEmailPage = lazy(async () => ({
  default: (await import('@/pages/confirm-email/confirm-email.page')).ConfirmEmailPage,
}))
const PrivacyPage = lazy(async () => ({
  default: (await import('@/pages/privacy/privacy.page')).PrivacyPage,
}))
const TermsPage = lazy(async () => ({
  default: (await import('@/pages/terms/terms.page')).TermsPage,
}))
const SupportPage = lazy(async () => ({
  default: (await import('@/pages/support/support.page')).SupportPage,
}))
const NotFoundPage = lazy(async () => ({
  default: (await import('@/pages/not-found/not-found.page')).NotFoundPage,
}))

const CollectionPage = lazy(() =>
  import('@/pages/collection/collection.page').then((module) => ({
    default: module.CollectionPage,
  }))
)
const ListsPage = lazy(async () => ({
  default: (await import('@/pages/lists/lists.page')).ListsPage,
}))
const ListPage = lazy(async () => ({ default: (await import('@/pages/lists/list.page')).ListPage }))
const CreateListPage = lazy(async () => ({
  default: (await import('@/pages/lists/create-list.page')).CreateListPage,
}))
const EditListPage = lazy(async () => ({
  default: (await import('@/pages/lists/edit-list.page')).EditListPage,
}))
const CreateEntryPage = lazy(() =>
  import('@/pages/create-entry/create-entry.page').then((module) => ({
    default: module.CreateEntryPage,
  }))
)
const EntryDetailPage = lazy(() =>
  import('@/pages/entry-detail/entry-detail.page').then((module) => ({
    default: module.EntryDetailPage,
  }))
)
const ImportPage = lazy(() =>
  import('@/pages/import/import.page').then((module) => ({ default: module.ImportPage }))
)
const ProfilePage = lazy(() =>
  import('@/pages/profile/profile.page').then((module) => ({ default: module.ProfilePage }))
)
const SimklPage = lazy(() =>
  import('@/pages/simkl/simkl.page').then((module) => ({ default: module.SimklPage }))
)
const RecommendationsPage = lazy(() =>
  import('@/pages/recommendations/recommendations.page').then((module) => ({
    default: module.RecommendationsPage,
  }))
)
const ChatPage = lazy(() =>
  import('@/pages/chat/chat.page').then((module) => ({ default: module.ChatPage }))
)
const GlyphAIConnectPage = lazy(() =>
  import('@/pages/chat/glyphai-connect.page').then((module) => ({
    default: module.GlyphAIConnectPage,
  }))
)
const FeedbackPage = lazy(() =>
  import('@/pages/feedback/feedback.page').then((module) => ({ default: module.FeedbackPage }))
)
const UserPage = lazy(() =>
  import('@/pages/user/user.page').then((module) => ({ default: module.UserPage }))
)
const CommunityPage = lazy(async () => ({
  default: (await import('@/pages/community/community.page')).CommunityPage,
}))
const PostPage = lazy(async () => ({
  default: (await import('@/pages/community/post.page')).PostPage,
}))
const NewPostPage = lazy(async () => ({
  default: (await import('@/pages/community/new-post.page')).NewPostPage,
}))
const EditPostPage = lazy(async () => ({
  default: (await import('@/pages/community/edit-post.page')).EditPostPage,
}))
const RulesPage = lazy(async () => ({
  default: (await import('@/pages/community/rules.page')).RulesPage,
}))
const InboxPage = lazy(() =>
  import('@/pages/inbox/inbox.page').then((module) => ({ default: module.InboxPage }))
)

// Chat, importación y recomendaciones llaman a un modelo en el servidor. Sin él (VITE_ENABLE_GLYPHAI=false), esas rutas explican cómo
// usar GlyphAI con la suscripción propia del usuario vía MCP.
function withGlyphAI(page: ReactElement): ReactElement {
  return env.glyphaiEnabled ? page : <GlyphAIConnectPage />
}

const router = createBrowserRouter([
  // ── Rutas públicas ─────────────────────────────────────────────────────────
  // La portada es pública. HomeFrame la enmarca con AppLayout si hay sesión y con
  // una cabecera propia si no; nunca redirige.
  // Las normas de la comunidad forman parte de las condiciones: usan el mismo marco.
  {
    element: <HomeFrame />,
    children: [
      { path: '/', element: <HomePage /> },
      { path: '/community/rules', element: <RulesPage /> },
    ],
  },
  { path: '/login', element: <LoginPage /> },
  { path: '/register', element: <RegisterPage /> },
  { path: '/recover', element: <RecoverPage /> },
  { path: '/confirm-email', element: <ConfirmEmailPage /> },
  { path: '/privacy', element: <PrivacyPage /> },
  { path: '/terms', element: <TermsPage /> },
  { path: '/support', element: <SupportPage /> },
  // TEMPORAL: preview de avatares para elegir estilo DiceBear. Eliminar al decidir.
  ...(import.meta.env.DEV
    ? [
        {
          path: '/avatar-preview',
          lazy: async () => {
            const { AvatarPreviewPage } = await import('@/pages/avatar-preview/avatar-preview.page')
            return { Component: AvatarPreviewPage }
          },
        },
      ]
    : []),

  // ── Rutas protegidas — requieren autenticación ─────────────────────────────
  // ProtectedRoute verifica la sesión. Si no hay token, redirige a /login.
  // AppLayout envuelve el contenido protegido con header y navegación.
  {
    element: <ProtectedRoute />,
    children: [
      {
        element: <AppLayout />,
        children: [
          { path: '/collection', element: <CollectionPage /> },
          { path: '/lists', element: <ListsPage /> },
          { path: '/lists/new', element: <CreateListPage /> },
          { path: '/lists/:id', element: <ListPage /> },
          { path: '/lists/:id/edit', element: <EditListPage /> },
          { path: '/community', element: <CommunityPage /> },
          { path: '/community/new', element: <NewPostPage /> },
          { path: '/community/:id', element: <PostPage /> },
          { path: '/community/:id/edit', element: <EditPostPage /> },
          { path: '/entries/new', element: <CreateEntryPage /> },
          { path: '/entries/:id', element: <EntryDetailPage /> },
          { path: '/import', element: withGlyphAI(<ImportPage />) },
          { path: '/recommendations', element: withGlyphAI(<RecommendationsPage />) },
          { path: '/chat', element: withGlyphAI(<ChatPage />) },
          { path: '/glyphai/connect', element: <GlyphAIConnectPage /> },
          // La página se quitó en la 1.2.1: analizar canales está en el «+» del chat.
          { path: '/discover/youtube', element: <Navigate to="/chat" replace /> },
          { path: '/feedback', element: <FeedbackPage /> },
          { path: '/inbox', element: <InboxPage /> },
          { path: '/profile', element: <ProfilePage /> },
          { path: '/users/:username', element: <UserPage /> },
          // Simkl devuelve aquí a la persona: la ruta está registrada en su panel.
          { path: '/profile/simkl', element: <SimklPage /> },
        ],
      },
    ],
  },

  { path: '*', element: <NotFoundPage /> },
])

// NOTA sobre Google OAuth:
// @react-oauth/google está instalada como dependencia, pero el componente
// GoogleLoginButton carga el script GSI directamente y usa el SDK
// `google.accounts.id` (no `useGoogleLogin`, que devuelve access_token).
// Ver comentario al inicio de google-login-button.tsx para el razonamiento
// completo. Mantener la dependencia preparada para usos futuros (ej:
// refresh tokens, hooks utilitarios como useGoogleOAuth).
export function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <ThemeProvider>
        <Suspense
          fallback={
            <p role="status" className="p-6 text-sm text-muted-foreground">
              Cargando página…
            </p>
          }
        >
          {/* Sin transiciones: al borrar la cuenta, la portada y el cierre de sesión van en el mismo pintado. */}
          <RouterProvider router={router} useTransitions={false} />
        </Suspense>
        <Toaster />
        {/* DevTools de TanStack Query SOLO en desarrollo. La condición con
            import.meta.env.DEV es explícita: en el build de producción este
            panel (el círculo flotante + pop-up "TANSTACK") nunca se monta. */}
        {import.meta.env.DEV && (
          <ReactQueryDevtools
            initialIsOpen={false}
            position="right"
            buttonPosition="bottom-right"
          />
        )}
      </ThemeProvider>
    </QueryClientProvider>
  )
}
