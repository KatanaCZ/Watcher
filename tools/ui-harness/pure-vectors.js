/* Pure-helper checks — keep in sync with src/ui.html podiumBuilds / filterSummaryText. */
(function vectors() {
  const esc = (s) => String(s ?? '');
  const I18N = {
    en: {
      'view.all': 'All', 'view.fav': 'Favourites', 'sort.rank': 'Progress', 'sort.commit': 'Last commit',
      'f.nvidia': 'NVIDIA', 'f.amd': 'AMD', 'bw.tab.low': 'Low-end',
    },
    fr: {
      'view.all': 'Tous', 'view.fav': 'Favoris', 'sort.rank': 'Progression', 'sort.commit': 'Dernier commit',
      'f.nvidia': 'NVIDIA', 'f.amd': 'AMD', 'bw.tab.low': 'Low-end',
    },
  };
  let lang = 'en';
  const t = (k, ...a) => String(I18N[lang][k] ?? I18N.en[k] ?? k).replace(/\{(\d)\}/g, (_, i) => a[i] ?? '');

  function podiumBuilds(builds, activeSrc) {
    let pool = [...builds];
    if (activeSrc === 'wt') {
      const avail = pool.filter((b) => !b.unavailable);
      if (avail.length) pool = avail;
    }
    pool.sort((a, b) => (a.rank ?? 9999) - (b.rank ?? 9999));
    return pool.slice(0, 3);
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

  const ranked = [
    { id: 'a', name: 'A', rank: 1, score: 90, unavailable: false },
    { id: 'b', name: 'B', rank: 2, score: 88, unavailable: false },
    { id: 'c', name: 'C', rank: 3, score: 85, unavailable: false },
    { id: 'd', name: 'D', rank: 4, score: 80, unavailable: false },
  ];
  const commitOrder = [ranked[3], ranked[0], ranked[2], ranked[1]];
  const topRank = podiumBuilds(commitOrder, 'wt');
  console.assert(topRank.length === 3 && topRank[0].id === 'a' && topRank[2].id === 'c', 'podium_rank_order_under_commit_sort');

  const wtUnavail = [
    { id: 'x', rank: 1, unavailable: true },
    { id: 'y', rank: 2, unavailable: false },
    { id: 'z', rank: 3, unavailable: false },
    { id: 'w', rank: 4, unavailable: false },
  ];
  const topWt = podiumBuilds(wtUnavail, 'wt');
  console.assert(topWt[0].id === 'y', 'podium_wt_skips_unavailable');

  const twoOnly = podiumBuilds([{ id: '1', rank: 1 }, { id: '2', rank: 5 }], 'pw');
  console.assert(twoOnly.length === 2, 'podium_fewer_than_three');

  const none = podiumBuilds([], 'bw');
  console.assert(none.length === 0, 'podium_empty');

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