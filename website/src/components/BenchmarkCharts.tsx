import { useState } from 'react';
import {
  Bar,
  BarChart,
  CartesianGrid,
  Cell,
  Legend,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from 'recharts';
import NumberFlow from '@number-flow/react';
import { BenchmarkData } from '../types';

interface BenchmarkChartsProps {
  data: BenchmarkData;
}

export function BenchmarkCharts({ data }: BenchmarkChartsProps) {
  const [view, setView] = useState<'tokens' | 'pct'>('tokens');
  const total = data.total;

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 20 }}>
      {/* KPI strip */}
      <div
        style={{
          display: 'grid',
          gridTemplateColumns: 'repeat(auto-fit, minmax(170px, 1fr))',
          gap: 12,
        }}
      >
        <div className="panel" style={{ padding: 16 }}>
          <div style={{ fontSize: 12, color: 'var(--text-muted)', marginBottom: 6 }}>Total Token Cut</div>
          <div className="font-display" style={{ fontSize: 28, fontWeight: 600, color: 'var(--success)' }}>
            -<NumberFlow value={total ? total.reductionPct : 78.2} format={{ maximumFractionDigits: 1 }} />%
          </div>
          <div style={{ fontSize: 11.5, color: 'var(--text-muted)', marginTop: 4 }}>tiktoken o200k_base</div>
        </div>

        <div className="panel" style={{ padding: 16 }}>
          <div style={{ fontSize: 12, color: 'var(--text-muted)', marginBottom: 6 }}>Raw vs Skeleton</div>
          <div className="font-display" style={{ fontSize: 24, fontWeight: 600, color: 'var(--text-primary)' }}>
            {total ? total.skeletonTokens.toLocaleString() : '11,927'}
          </div>
          <div style={{ fontSize: 11.5, color: 'var(--text-muted)', marginTop: 4 }}>
            down from {total ? total.rawTokens.toLocaleString() : '54,612'} tokens
          </div>
        </div>

        <div className="panel" style={{ padding: 16 }}>
          <div style={{ fontSize: 12, color: 'var(--text-muted)', marginBottom: 6 }}>Corpus Measured</div>
          <div className="font-display" style={{ fontSize: 24, fontWeight: 600, color: 'var(--text-primary)' }}>
            {total ? total.files : 33} files
          </div>
          <div style={{ fontSize: 11.5, color: 'var(--text-muted)', marginTop: 4 }}>
            {total ? total.symbols : 218} symbols parsed
          </div>
        </div>

        <div className="panel" style={{ padding: 16 }}>
          <div style={{ fontSize: 12, color: 'var(--text-muted)', marginBottom: 6 }}>Stat Cache Speedup</div>
          <div className="font-display" style={{ fontSize: 28, fontWeight: 600, color: 'var(--accent-text)' }}>
            <NumberFlow value={data.statCache.speedup} format={{ maximumFractionDigits: 1 }} />x
          </div>
          <div style={{ fontSize: 11.5, color: 'var(--text-muted)', marginTop: 4 }}>
            {data.statCache.coldMs}ms → {data.statCache.warmMs}ms
          </div>
        </div>
      </div>

      {/* Interactive Chart Card */}
      <div className="panel-lg" style={{ padding: 20 }}>
        <div
          style={{
            display: 'flex',
            flexWrap: 'wrap',
            alignItems: 'center',
            justifyContent: 'space-between',
            gap: 12,
            marginBottom: 18,
          }}
        >
          <div>
            <h3 style={{ margin: 0, fontSize: 16, fontWeight: 600 }}>
              {view === 'tokens' ? 'Raw vs. Skeleton Tokens by Crate' : 'Token Reduction (%) by Crate'}
            </h3>
            <p style={{ margin: '4px 0 0', fontSize: 12.5, color: 'var(--text-muted)' }}>
              Measured directly on Lattice with <code>lt bench</code> (no bytes/4 estimates).
            </p>
          </div>
          <div style={{ display: 'flex', gap: 4, padding: 3, background: 'var(--bg-surface-2)', borderRadius: 8, border: '1px solid var(--border-hairline)' }}>
            <button
              type="button"
              onClick={() => setView('tokens')}
              className="header-nav-btn"
              data-active={view === 'tokens'}
              style={{ fontSize: 12, padding: '5px 10px' }}
            >
              Token Volume
            </button>
            <button
              type="button"
              onClick={() => setView('pct')}
              className="header-nav-btn"
              data-active={view === 'pct'}
              style={{ fontSize: 12, padding: '5px 10px' }}
            >
              Reduction %
            </button>
          </div>
        </div>

        <div style={{ width: '100%', height: 320 }}>
          <ResponsiveContainer width="100%" height="100%">
            {view === 'tokens' ? (
              <BarChart data={data.rows} margin={{ top: 8, right: 12, left: 0, bottom: 8 }}>
                <CartesianGrid strokeDasharray="3 3" stroke="rgba(148,163,184,0.14)" vertical={false} />
                <XAxis dataKey="group" tick={{ fill: '#9ca3af', fontSize: 11.5 }} axisLine={false} tickLine={false} />
                <YAxis tick={{ fill: '#9ca3af', fontSize: 11.5 }} axisLine={false} tickLine={false} />
                <Tooltip
                  contentStyle={{
                    background: 'var(--bg-surface-2)',
                    border: '1px solid var(--border-strong)',
                    borderRadius: 8,
                    fontSize: 12.5,
                    color: 'var(--text-primary)',
                  }}
                />
                <Legend wrapperStyle={{ fontSize: 12 }} />
                <Bar dataKey="rawTokens" name="Raw Tokens" fill="#4b5563" radius={[4, 4, 0, 0]} />
                <Bar dataKey="skeletonTokens" name="Skeleton Tokens" fill="#5e6ad2" radius={[4, 4, 0, 0]} />
              </BarChart>
            ) : (
              <BarChart data={data.rows} margin={{ top: 8, right: 12, left: 0, bottom: 8 }}>
                <CartesianGrid strokeDasharray="3 3" stroke="rgba(148,163,184,0.14)" vertical={false} />
                <XAxis dataKey="group" tick={{ fill: '#9ca3af', fontSize: 11.5 }} axisLine={false} tickLine={false} />
                <YAxis unit="%" domain={[0, 100]} tick={{ fill: '#9ca3af', fontSize: 11.5 }} axisLine={false} tickLine={false} />
                <Tooltip
                  formatter={(v: number) => [`-${v.toFixed(1)}%`, 'Token Cut']}
                  contentStyle={{
                    background: 'var(--bg-surface-2)',
                    border: '1px solid var(--border-strong)',
                    borderRadius: 8,
                    fontSize: 12.5,
                    color: 'var(--text-primary)',
                  }}
                />
                <Bar dataKey="reductionPct" name="Token Cut (%)" radius={[4, 4, 0, 0]}>
                  {data.rows.map((row) => (
                    <Cell key={row.group} fill={row.reductionPct >= 70 ? '#34d399' : '#5e6ad2'} />
                  ))}
                </Bar>
              </BarChart>
            )}
          </ResponsiveContainer>
        </div>
      </div>
    </div>
  );
}
