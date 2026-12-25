interface SectionHeaderProps {
  id: string
  title: string
  children?: React.ReactNode
}

// Titular de sección con su selector y, opcionalmente, un enlace al final.
export function SectionHeader({ id, title, children }: SectionHeaderProps) {
  return (
    <div className="mb-[18px] flex flex-wrap items-baseline gap-x-[22px] gap-y-2">
      <h2
        id={id}
        className="font-display text-[30px] font-extrabold leading-[1.1] tracking-[-0.01em]"
      >
        {title}
      </h2>
      {children}
    </div>
  )
}
