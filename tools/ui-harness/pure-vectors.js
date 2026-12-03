/* Pure-helper checks — keep in sync with src/ui.html sinceNetLines / filterSummaryText. */
(function vectors() {
  const esc = (s) => String(s ?? '');
  const pct = (n) => (Math.round(n * 10) / 10).toLocaleString('en-GB');
  const ms = (v) => (typeof v === 'number' ? v * 1000 : Date.parse(v));
  const I18N = {
    en: {
      'view.all': 'All', 'view.fav': 'Favourites', 'sort.rank': 'Progress', 'sort.commit': 'Last commit',
      'f.nvidia': 'NVIDIA', 'f.amd': 'AMD', 'bw.tab.low': 'Low-end',
      'move.new': 'NEW', 'since.deltaPt': '{0} pt', 'since.deltaPct': '{0} %',
      'since.commit': 'new commit', 'since.release': 'release {0}',
    },
    fr: {
      'view.all': 'Tous', 'view.fav': 'Favoris', 'sort.rank': 'Progression', 'sort.commit': 'Dernier commit',
      'f.nvidia': 'NVIDIA', 'f.amd': 'AMD', 'bw.tab.low': 'Low-end',
      'move.new': 'NOUVEAU', 'since.deltaPt': '{0} pt', 'since.deltaPct': '{0} %',
      'since.commit': 'nouveau commit', 'since.release': 'release {0}',
    },
  };
  let lang = 'en';
  const t = (k, ...a) => String(I18N[lang][k] ?? I18N.en[k] ?? k).replace(/\{(\d)\}/g, (_, i) => a[i] ?? '');

  function buildScore(b, activeSrc) {
    if (activeSrc === 'wt') return b.score;
    if (activeSrc === 'pw') return b.lab?.score;
    return b.score;
  }

  function formatSinceLine(b, activeSrc, sinceSec) {
    let rankDelta = 0;
    let scoreDelta = 0;
    const m = b.move;
    const isNew = !!(m && m.at >= sinceSec && m.prevRank == null);
    if (m && m.at >= sinceSec) {
      if (m.prevRank != null && b.rank != null) rankDelta = m.prevRank - b.rank;
      const cur = buildScore(b, activeSrc);
      if (m.prevScore != null && cur != null) scoreDelta = cur - m.prevScore;
    }
    if (Array.isArray(b.hist) && b.hist.length >= 2) {
      let atThen = b.hist[0][1];
      for (const p of b.hist) {
        if (p[0] <= sinceSec) atThen = p[1];
        else break;
      }
      const nowSc = b.hist[b.hist.length - 1][1];
      if (!m || m.at < sinceSec) scoreDelta = nowSc - atThen;
    }
    const parts = [];
    if (isNew) parts.push(t('move.new'));
    else if (rankDelta) parts.push(`${rankDelta > 0 ? '▲' : '▼'}${Math.abs(rankDelta)}`);
    if (Math.abs(scoreDelta) >= 0.05) {
      const sign = scoreDelta > 0 ? '+' : '−';
      const v = sign + pct(Math.abs(scoreDelta));
      parts.push(activeSrc === 'wt' ? t('since.deltaPt', v) : t('since.deltaPct', v));
    }
    const commitSince = b.commit && ms(b.commit.date) / 1000 >= sinceSec;
    const rel = b.release;
    const relSince = rel && rel.date && ms(rel.date) / 1000 >= sinceSec;
    if (commitSince) parts.push(t('since.commit'));
    if (relSince) {
      const title = String(rel.title || '').trim();
      const short = title.length > 24 ? title.slice(0, 23) + '…' : title;
      parts.push(t('since.release', short || '…'));
    }
    if (!parts.length) return null;
    const mag = Math.abs(rankDelta) * 1000 + Math.abs(scoreDelta) + (isNew ? 500 : 0) + (commitSince ? 10 : 0) + (relSince ? 10 : 0);
    return { text: parts.join(' · '), mag };
  }

  function sinceNetLines(opts) {
    const { src: activeSrc, lastAt, nowMs, builds, isFav } = opts;
    const nowSec = nowMs / 1000;
    const sinceSec = lastAt > 0 ? lastAt : nowSec - 86400;
    let partial = false;
    for (const b of builds) {
      const h = b.hist;
      if (Array.isArray(h) && h.length && h[0][0] > sinceSec) partial = true;
    }
    const rows = [];
    for (const b of builds) {
      if (!b?.id) continue;
      const line = formatSinceLine(b, activeSrc, sinceSec);
      if (!line) continue;
      rows.push({ id: b.id, name: b.name || b.id, text: line.text, mag: line.mag, fav: isFav(b.id) });
    }
    rows.sort((a, b) => (Number(b.fav) - Number(a.fav)) || (b.mag - a.mag));
    return { lines: rows.slice(0, 5).map((r) => `<b>${esc(r.name)}</b> ${esc(r.text)}`), partial };
  }

  function applyWtVendorFilter(rows, brand) {
    if (!brand) return rows;
    const want = String(brand).toLowerCase();
    return rows.filter((b) => (b.vendors || []).some((v) => String(v).toLowerCase() === want));
  }

  function filterSummaryText(activeSrc, state) {
    const parts = [state.view === 'fav' ? t('view.fav') : t('view.all')];
    parts.push(state.sort === 'commit' ? t('sort.commit') : t('sort.rank'));
    if (activeSrc === 'wt' && state.wtGpu) parts.push(state.wtGpu === 'nvidia' ? t('f.nvidia') : t('f.amd'));
    return parts.join(' · ');
  }

  const nowMs = 1_700_000_000_000;
  const builds = [
    { id: 'a', name: 'A', rank: 1, score: 50, hist: [[1_699_800_000, 45], [1_700_000_000, 50]], move: { at: 1_699_950_000, prevRank: 3, prevScore: 44 } },
    { id: 'b', name: 'B', rank: 2, score: 48, hist: [[1_699_800_000, 47], [1_700_000_000, 48]], move: { at: 1_699_950_000, prevRank: 4, prevScore: 47.5 } },
  ];
  const anchor = 1_699_900_000;
  const favFirst = sinceNetLines({ src: 'wt', lastAt: anchor, nowMs, builds, isFav: (id) => id === 'b' });
  console.assert(favFirst.lines[0].includes('B'), 'sinceNetLines_fav_first');

  const partial = sinceNetLines({
    src: 'wt',
    lastAt: 1_600_000_000,
    nowMs,
    builds: [{ id: 'a', name: 'A', rank: 1, score: 50, hist: [[1_699_800_000, 45], [1_700_000_000, 50]] }],
    isFav: () => false,
  });
  console.assert(partial.partial === true, 'sinceNetLines_partial');

  const withAnchor = sinceNetLines({ src: 'wt', lastAt: anchor, nowMs, builds, isFav: () => false });
  const afterShown = sinceNetLines({ src: 'wt', lastAt: nowMs / 1000, nowMs, builds, isFav: () => false });
  console.assert(afterShown.lines.length < withAnchor.lines.length, 'since_shrinks_if_lastAt_now');
  const frozen = sinceNetLines({ src: 'wt', lastAt: anchor, nowMs, builds, isFav: () => false });
  console.assert(JSON.stringify(frozen.lines) === JSON.stringify(withAnchor.lines), 'sinceAnchor_stable_across_updates');

  const pwFmt = sinceNetLines({
    src: 'pw',
    lastAt: anchor,
    nowMs,
    builds: [{ id: 'x', name: 'X', rank: 2, lab: { score: 50 }, hist: [[1_699_800_000, 48], [1_700_000_000, 50]], move: { at: 1_699_950_000, prevRank: 4, prevScore: 48.2 } }],
    isFav: () => false,
  });
  console.assert(pwFmt.lines[0].includes(' %'), 'since_pw_score_has_pct');
  console.assert(pwFmt.lines[0].includes('▲'), 'since_rank_arrow');

  lang = 'en';
  const sumEn = filterSummaryText('wt', { view: 'all', sort: 'rank', wtGpu: '' });
  console.assert(sumEn.includes('All'), 'filterSummaryText_en_all');
  lang = 'fr';
  const sumFr = filterSummaryText('wt', { view: 'all', sort: 'rank', wtGpu: '' });
  console.assert(sumFr.includes('Tous'), 'filterSummaryText_fr_tous');

  const gpuFilt = applyWtVendorFilter([{ id: 'a', vendors: ['nvidia'] }, { id: 'b', vendors: ['amd'] }], 'amd');
  console.assert(gpuFilt.length === 1 && gpuFilt[0].id === 'b', 'applyWtVendorFilter_amd');
  console.assert(applyWtVendorFilter([{ vendors: ['nvidia'] }], 'amd').length === 0, 'applyWtVendorFilter_no_match');

  const sumGpu = filterSummaryText('wt', { view: 'all', sort: 'rank', wtGpu: 'nvidia' });
  console.assert(sumGpu.includes('NVIDIA'), 'filterSummaryText_wt_gpu');

  console.log('pure-vectors: ok');
})();