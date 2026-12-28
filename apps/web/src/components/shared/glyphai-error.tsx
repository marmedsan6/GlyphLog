export function GlyphAiError({ message, paused }: { message: string; paused: boolean }) {
  return (
    <>
      {message}
      {paused && (
        <a className="ml-1 underline" href="/glyphai/connect">
          Cómo conectar tu asistente
        </a>
      )}
    </>
  )
}
