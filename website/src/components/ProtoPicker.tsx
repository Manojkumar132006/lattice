import { useEffect, useLayoutEffect, useRef, useState } from 'react';

interface ProtoPickerProps {
  variants: string[];
  activeIndex: number;
  onSelect: (index: number) => void;
  onReplay?: () => void;
}

/**
 * Verbatim floating picker chrome specified in PICKER.md.
 * Keyboard: 1-N switches variants, ArrowLeft/ArrowRight cycles, R replays.
 */
export function ProtoPicker({ variants, activeIndex, onSelect, onReplay }: ProtoPickerProps) {
  const pickerRef = useRef<HTMLElement | null>(null);
  const btnRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const [highlightStyle, setHighlightStyle] = useState<{ width: number; x: number }>({ width: 0, x: 0 });
  const [ready, setReady] = useState(false);

  const measure = () => {
    const el = btnRefs.current[activeIndex];
    if (!el) return;
    setHighlightStyle({ width: el.offsetWidth, x: el.offsetLeft });
  };

  useLayoutEffect(() => {
    measure();
  }, [activeIndex, variants.length]);

  useEffect(() => {
    const id1 = requestAnimationFrame(() => {
      const id2 = requestAnimationFrame(() => setReady(true));
      return () => cancelAnimationFrame(id2);
    });
    window.addEventListener('resize', measure);
    return () => {
      cancelAnimationFrame(id1);
      window.removeEventListener('resize', measure);
    };
  }, [activeIndex]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (target && (/^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName) || target.isContentEditable)) return;
      if (e.metaKey || e.ctrlKey || e.altKey) return;

      const num = parseInt(e.key, 10);
      if (num >= 1 && num <= variants.length) {
        onSelect(num - 1);
      } else if (e.key === 'ArrowRight') {
        onSelect((activeIndex + 1) % variants.length);
      } else if (e.key === 'ArrowLeft') {
        onSelect((activeIndex - 1 + variants.length) % variants.length);
      } else if ((e.key === 'r' || e.key === 'R') && onReplay) {
        onReplay();
      }
    };
    document.addEventListener('keydown', onKeyDown);
    return () => document.removeEventListener('keydown', onKeyDown);
  }, [activeIndex, variants.length, onSelect, onReplay]);

  return (
    <nav
      ref={pickerRef}
      className="proto-picker"
      aria-label="Prototype variants"
      data-ready={ready ? '' : undefined}
    >
      <span
        className="proto-picker-highlight"
        aria-hidden="true"
        style={{
          width: `${highlightStyle.width}px`,
          transform: `translateX(${highlightStyle.x}px)`,
        }}
      />
      {variants.map((label, i) => {
        const isActive = i === activeIndex;
        return (
          <button
            key={label}
            ref={(el) => {
              btnRefs.current[i] = el;
            }}
            type="button"
            className="proto-picker-item"
            data-active={isActive ? '' : undefined}
            aria-current={isActive ? 'true' : undefined}
            onClick={() => onSelect(i)}
          >
            {label}
          </button>
        );
      })}
      {onReplay && (
        <>
          <span className="proto-picker-divider" aria-hidden="true" />
          <button
            type="button"
            className="proto-picker-item proto-picker-replay"
            aria-label="Replay animation (R)"
            onClick={onReplay}
          >
            ↻
          </button>
        </>
      )}
    </nav>
  );
}
