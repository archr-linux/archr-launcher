// Launcher mínimo — renderizador das maquetes. Roda no navegador e imita o
// renderizador proposto (docs/superpowers/specs/2026-12-28-launcher-minimal-design.md):
// uma grade lógica de pixels (320x240 a 640x480, escala inteira), 4 tons,
// fonte bitmap (Fusion Pixel 10/12 px, OFL), linhas de 1 px e só texto.
// Nada de imagem, gradiente, sombra ou suavização.
'use strict';
(function () {
  const PALETTES = {
    verde: ['#c8d89a', '#8ba832', '#3d6b35', '#13301a'],
    cinza: ['#dcdcd2', '#a3a39a', '#5c5c55', '#1e1e1c'],
    ambar: ['#f7dca4', '#c98e3a', '#6e4318', '#24130a'],
    contraste: ['#ffffff', '#b4b4b4', '#505050', '#000000'],
  };
  // Escala inteira: a maior que deixa ao menos 320x240 lógicos, nunca menos de 2.
  const scaleFor = (W, H) => Math.max(2, Math.floor(Math.min(W / 320, H / 240)));
  const ROW = 14; // linha de lista com a fonte de 10 px (ascent 11 + descent 3)

  class G {
    constructor(W, H) {
      this.s = scaleFor(W, H);
      this.w = Math.floor(W / this.s);
      this.h = Math.floor(H / this.s);
      this.px = new Uint8Array(this.w * this.h); // tom 0 = fundo
      this.issues = [];
      this.texts = [];
      this.wide = this.w >= 320; // duas colunas só com 320 lógicos ou mais
    }
    fill(x, y, w, h, c) {
      const x0 = Math.max(0, x | 0), y0 = Math.max(0, y | 0);
      const x1 = Math.min(this.w, (x + w) | 0), y1 = Math.min(this.h, (y + h) | 0);
      for (let j = y0; j < y1; j++) this.px.fill(c, j * this.w + x0, j * this.w + x1);
    }
    dot(x, y, c) { if (x >= 0 && y >= 0 && x < this.w && y < this.h) this.px[y * this.w + x] = c; }
    hl(x, y, w, c = 3) { this.fill(x, y, w, 1, c); }
    vl(x, y, h, c = 3) { this.fill(x, y, 1, h, c); }
    rect(x, y, w, h, c = 3) { this.hl(x, y, w, c); this.hl(x, y + h - 1, w, c); this.vl(x, y, h, c); this.vl(x + w - 1, y, h, c); }
    // Caixa de menu: borda dupla de 1 px, fundo liso.
    box(x, y, w, h, title) {
      this.fill(x - 2, y - 2, w + 4, h + 4, 0);
      this.rect(x, y, w, h, 3);
      this.rect(x + 2, y + 2, w - 4, h - 4, 3);
      if (title) {
        const tw = this.measure(title, 10);
        this.fill(x + 8, y, tw + 6, 5, 0);
        this.text(x + 11, y - 5, title, { c: 3 });
      }
    }
    // Linha pontilhada (separador fraco).
    dots(x, y, w, c = 1) { for (let i = 0; i < w; i += 2) this.dot(x + i, y, c); }
    font(f) { return window.FONTS[f]; }
    glyph(ch, f) {
      const g = this.font(f).glyphs[ch.codePointAt(0)];
      if (!g) { this.issues.push(`glyph missing U+${ch.codePointAt(0).toString(16).toUpperCase()} (${ch})`); return this.font(f).glyphs[63]; }
      return g;
    }
    // Um caractere centrado pela altura das maiúsculas (teclas, selos).
    cap(cx, cy, str, o = {}) {
      const F = this.font(o.f || 10), capH = o.f === 12 ? 9 : 7;
      return this.text(cx, Math.round(cy - capH / 2) - (F.ascent - capH), str, { ...o, align: 'center' });
    }
    measure(str, f = 10) { let w = 0; for (const ch of str) w += this.glyph(ch, f)[0]; return w; }
    // O texto cortado com "…" em max pixels, como text() corta.
    fit(str, max, f = 10) {
      str = String(str);
      if (this.measure(str, f) <= max) return str;
      while (str.length && this.measure(str + '…', f) > max) str = str.slice(0, -1);
      return str.replace(/\s+$/, '') + '…';
    }
    // Onde a tinta do texto começa e termina (exclusivo), a partir da origem.
    ink(str, f = 10) {
      let x = 0, left = null, right = 0;
      for (const ch of str) {
        const [dw, bw, , bx] = this.glyph(ch, f);
        if (left === null) left = bx;
        right = Math.max(right, x + bx + bw);
        x += dw;
      }
      return [left || 0, right];
    }
    // Texto: y é o topo da caixa da linha (ascent + descent).
    text(x, y, str, o = {}) {
      const f = o.f || 10, c = o.c === undefined ? 3 : o.c, F = this.font(f);
      str = String(str);
      if (o.upper) str = str.toLocaleUpperCase('pt-BR');
      let w = this.measure(str, f);
      if (o.max !== undefined && w > o.max) {
        if (o.strict) this.issues.push(`text cut: "${str.slice(0, 40)}"`);
        while (str.length && this.measure(str + '…', f) > o.max) str = str.slice(0, -1);
        str = str.replace(/\s+$/, '') + '…';
        w = this.measure(str, f);
      }
      if (o.align === 'right') x -= w;
      else if (o.align === 'center') x -= Math.floor(w / 2);
      const base = y + F.ascent;
      let cx = x;
      for (const ch of str) {
        const [dw, bw, bh, bx, by, hex] = this.glyph(ch, f);
        const bpr = Math.ceil(bw / 8);
        for (let r = 0; r < bh; r++) {
          const row = parseInt(hex.substr(r * bpr * 2, bpr * 2) || '0', 16);
          for (let k = 0; k < bw; k++) {
            if (row & (1 << (bpr * 8 - 1 - k))) this.dot(cx + bx + k, base - by - bh + r, c);
          }
        }
        cx += dw;
      }
      const box = { x, y, r: x + w, b: y + F.ascent + F.descent, t: str, layer: o.layer !== undefined ? o.layer : (this.cur || 0) };
      if (box.x < 0 || box.y < 0 || box.r > this.w || box.b > this.h) this.issues.push(`text off screen: "${str.slice(0, 40)}"`);
      this.texts.push(box);
      return w;
    }
    wrap(str, max, f = 10) {
      const out = [];
      for (const para of String(str).split('\n')) {
        let line = '';
        for (const word of para.split(' ')) {
          const t = line ? line + ' ' + word : word;
          if (this.measure(t, f) <= max) line = t;
          else { if (line) out.push(line); line = word; }
        }
        out.push(line);
      }
      return out;
    }
    // Sobe uma camada: o que vier depois (diálogo, aviso) cobre o que já está
    // desenhado; a checagem de sobreposição só compara textos da mesma camada.
    layer() { this.cur = (this.cur || 0) + 1; return this.cur; }
  }

  // ---------- ícones de linha (pixels, 1 px) ----------
  const ICON = {
    // 13x7: bateria com nível em 4 barras
    battery(g, x, y, level, charging) {
      g.rect(x, y, 12, 7, 3); g.fill(x + 12, y + 2, 1, 3, 3);
      const bars = Math.max(0, Math.min(4, Math.ceil(level / 25)));
      for (let i = 0; i < bars; i++) g.fill(x + 2 + i * 2 + i * 0, y + 2, 2, 3, level <= 10 ? 2 : 3);
      if (charging) { g.fill(x + 5, y + 1, 1, 5, 0); g.dot(x + 4, y + 3, 0); g.dot(x + 6, y + 3, 0); }
    },
    // 9x7: Wi-Fi em barras crescentes
    wifi(g, x, y, bars, c = 3, height = 8) {
      const off = c === 0 ? 2 : 1;
      for (let i = 0; i < 4; i++) {
        const h = Math.max(1, height - (3 - i) * 2);
        g.fill(x + i * 3, y + height - h, 2, h, i < bars ? c : off);
      }
    },
    // cadeado 5x6
    lock(g, x, y, c = 3) { g.hl(x + 1, y, 3, c); g.dot(x, y + 1, c); g.dot(x + 4, y + 1, c); g.fill(x, y + 2, 5, 4, c); },
    // Bluetooth 5x7 (runa em linhas)
    bt(g, x, y, c = 3) { g.vl(x + 2, y, 7, c); g.dot(x + 3, y + 1, c); g.dot(x + 4, y + 2, c); g.dot(x + 3, y + 3, c); g.dot(x + 1, y + 2, c); g.dot(x, y + 1, c); g.dot(x + 1, y + 4, c); g.dot(x, y + 5, c); g.dot(x + 4, y + 4, c); g.dot(x + 3, y + 5, c); },
    // cursor ▶ de 4x7 em pixels
    cursor(g, x, y, c = 3) { for (let i = 0; i < 4; i++) g.vl(x + i, y + i, 7 - 2 * i, c); },
    // caixa de seleção 7x7
    check(g, x, y, on, c = 3) { g.rect(x, y, 7, 7, c); if (on) g.fill(x + 2, y + 2, 3, 3, c); },
    // interruptor 13x7: trilho e botão
    toggle(g, x, y, on, c = 3) { g.rect(x, y, 13, 7, c); if (on) g.fill(x + 7, y + 2, 4, 3, c); else g.fill(x + 2, y + 2, 4, 3, c === 0 ? 0 : 1); },
    // pasta 9x7
    folder(g, x, y, c = 3) { g.hl(x, y, 4, c); g.rect(x, y + 1, 9, 6, c); },
  };

  // ---------- componentes ----------
  const UI = {
    // Linha de estado: título à esquerda; relógio, Wi-Fi, bateria à direita.
    status(g, title, o = {}) {
      const bat = o.bat === undefined ? 78 : o.bat;
      g.text(4, 1, title, { upper: true, max: g.w - 104 });
      // Da direita para a esquerda, o mesmo vão entre a tinta de cada item;
      // os ícones da altura de um dígito, apoiados na linha de base do texto.
      const GAP = 4, cap = 7, top = 1 + 11 - cap;
      let right = g.w - 4;
      const pct = `${bat}%`;
      g.text(right, 1, pct, { align: 'right' });
      right = right - g.measure(pct) + g.ink(pct)[0] - GAP;
      right -= 13; ICON.battery(g, right, top, bat, o.charging); right -= GAP;
      if (o.wifi !== 0) { right -= 11; ICON.wifi(g, right, top, o.wifi === undefined ? 3 : o.wifi, 3, cap); right -= GAP; }
      if (o.bt) { right -= 5; ICON.bt(g, right, top); right -= GAP; }
      const clock = o.clock || '14:32';
      g.text(right - g.ink(clock)[1], 1, clock);
      g.hl(0, 15, g.w, 3);
    },
    // Rodapé: letra do botão numa caixa de 1 px e o rótulo.
    footer(g, hints, o = {}) {
      const y = g.h - 15;
      g.hl(0, y - 1, g.w, 3);
      let x = 4;
      for (const [btn, label] of hints) {
        const bw = g.measure(btn) + 5;
        g.rect(x, y + 2, bw, 11, 3);
        g.text(x + 3, y, btn);
        x += bw + 3;
        x += g.text(x, y, label) + 9;
      }
      if (x - 9 > g.w - 2) g.issues.push('footer: hints do not fit');
      if (o.right) g.text(g.w - 4, y, o.right, { align: 'right', c: 2 });
    },
    // Lista de linhas: {t, r, sec, dim, star, toggle, check, folder, value}
    list(g, rows, o) {
      const x0 = o.x0 || 0, x1 = o.x1 || g.w, top = o.top, bottom = o.bottom;
      const n = Math.floor((bottom - top) / ROW);
      let first = 0;
      if (o.sel >= n) first = Math.min(o.sel - Math.floor(n / 2), rows.length - n);
      const shown = rows.slice(first, first + n);
      const scroll = rows.length > n;
      const right = x1 - (scroll ? 8 : 4);
      shown.forEach((r, i) => {
        const y = top + i * ROW, idx = first + i, sel = idx === o.sel;
        if (r.sec) {
          const tw = g.text(x0 + 6, y + 1, r.sec, { c: 2, upper: true, f: 10 });
          g.dots(x0 + 10 + tw, y + 9, right - (x0 + 10 + tw), 1);
          return;
        }
        const c = sel ? 0 : r.dim ? 2 : 3;
        if (sel) { g.fill(x0 + 2, y, right - x0 - 1, ROW, 3); ICON.cursor(g, x0 + 5, y + 4, 0); }
        let lx = x0 + 14;
        if (r.folder) { ICON.folder(g, lx, y + 4, c); lx += 13; }
        let rw = 0;
        // O rótulo guarda o seu lugar: um valor longo demais é cortado antes,
        // até um terço da linha; o rótulo depois.
        const star = r.star ? ' ★' : '';
        const room = right - 2 - lx - (r.lock ? 10 : 0) - (r.bars !== undefined ? 16 : 0);
        const budget = Math.max(room - g.measure(r.t + star) - 8, Math.floor(room / 3));
        if (r.toggle !== undefined) rw = g.text(right - 2, y, r.toggle ? 'Ligado' : 'Desligado', { align: 'right', c: sel ? 0 : r.toggle ? 3 : 2 }) + 8;
        else if (r.check !== undefined) { ICON.check(g, right - 9, y + 4, r.check, c); rw = 13; }
        else if (r.value !== undefined) {
          const v = sel ? `◀ ${g.fit(r.value, budget - g.measure('◀  ▶'))} ▶` : g.fit(r.value, budget);
          rw = g.text(right - 2, y, v, { align: 'right', c: sel ? 0 : 2 }) + 8;
        } else if (r.r !== undefined) rw = g.text(right - 2, y, g.fit(r.r, budget), { align: 'right', c: sel ? 0 : 2 }) + 8;
        if (r.lock) { ICON.lock(g, right - rw - 8, y + 5, c); rw += 10; }
        if (r.bars !== undefined) { ICON.wifi(g, right - rw - 13, y + 3, r.bars, c); rw += 16; }
        g.text(lx, y, r.t + star, { c, max: right - rw - lx - 2 });
      });
      if (scroll) {
        const x = x1 - 4, h = n * ROW;
        g.vl(x + 1, top, h, 1);
        const th = Math.max(6, Math.round(h * n / rows.length));
        const ty = top + Math.round((h - th) * first / Math.max(1, rows.length - n));
        g.fill(x, ty, 3, th, 3);
      }
      return { first, n };
    },
    // Fatos em duas colunas: rótulo (tom 2) e valor.
    facts(g, x, y, w, items) {
      const lw = Math.max(...items.map(([k]) => g.measure(k))) + 8;
      items.forEach(([k, v], i) => {
        g.text(x, y + i * ROW, k, { c: 2 });
        g.text(x + lw, y + i * ROW, v, { max: w - lw });
      });
      return y + items.length * ROW;
    },
    // Botões de ação dentro do conteúdo: [A Jogar]
    buttons(g, x, y, items, focus) {
      for (const [i, [btn, label]] of items.entries()) {
        const t = `${btn} ${label}`;
        const w = g.measure(t) + 10;
        if (i === focus) { g.fill(x, y, w, ROW, 3); g.text(x + 5, y, t, { c: 0 }); } else { g.rect(x, y, w, ROW, 3); g.text(x + 5, y, t); }
        x += w + 4;
      }
      if (x - 4 > g.w - 2) g.issues.push('buttons do not fit');
    },
    // Pergunta centrada: título, texto, botões (Cancelar com o foco).
    dialog(g, o) {
      g.layer();
      const w = Math.min(g.w - 16, o.w || 260);
      const lines = o.body ? g.wrap(o.body, w - 20) : [];
      const h = 22 + lines.length * 13 + (o.title ? 16 : 0) + 22;
      const x = Math.floor((g.w - w) / 2), y = Math.floor((g.h - h) / 2);
      g.box(x, y, w, h);
      let ty = y + 8;
      if (o.title) { g.text(x + 10, ty, o.title, { f: 12, max: w - 20, strict: true, layer: g.cur }); ty += 18; }
      for (const l of lines) { g.text(x + 10, ty, l, { layer: g.cur }); ty += 13; }
      ty += 4;
      let bx = x + w - 10;
      const bs = o.buttons.map((b) => [b, g.measure(b) + 14]);
      for (let i = bs.length - 1; i >= 0; i--) {
        const [b, bw] = bs[i];
        bx -= bw;
        if (i === o.focus) { g.fill(bx, ty, bw, ROW, 3); g.text(bx + 7, ty, b, { c: 0, layer: g.cur }); } else { g.rect(bx, ty, bw, ROW, 3); g.text(bx + 7, ty, b, { layer: g.cur }); }
        bx -= 6;
      }
    },
    // Aviso no canto (faixa de toast): caixa de 1 px com título e linha.
    toast(g, title, sub, o = {}) {
      g.layer();
      const w = Math.min(g.w - 8, Math.max(g.measure(title, 10), sub ? g.measure(sub) : 0) + 22);
      const h = sub ? 34 : 20;
      const x = g.w - w - 4, y = o.bottom ? g.h - 17 - h - 3 : 19;
      g.fill(x, y, w, h, 0); g.rect(x, y, w, h, 3); g.fill(x, y, 3, h, 3);
      g.text(x + 9, y + 3, title, { layer: g.cur });
      if (sub) g.text(x + 9, y + 17, sub, { c: 2, layer: g.cur });
    },
    // Barra de progresso em linhas.
    bar(g, x, y, w, pct) { g.rect(x, y, w, 7, 3); g.fill(x + 2, y + 2, Math.round((w - 4) * pct / 100), 3, 3); },
  };

  function render(id, W, H, pal) {
    const s = window.SCREENS.find((x) => x.id === id);
    const g = new G(W, H);
    s.draw(g, UI, ICON);
    // textos sobrepostos (mesma camada)
    const t = g.texts;
    for (let i = 0; i < t.length; i++) for (let j = i + 1; j < t.length; j++) {
      const a = t[i], b = t[j];
      if (a.layer !== b.layer) continue;
      const ow = Math.min(a.r, b.r) - Math.max(a.x, b.x), oh = Math.min(a.b, b.b) - Math.max(a.y, b.y);
      if (ow > 1 && oh > 4) g.issues.push(`text overlaps: "${a.t.slice(0, 24)}" x "${b.t.slice(0, 24)}"`);
    }
    const colors = PALETTES[pal || s.pal || 'verde'].map((h) => [1, 3, 5].map((k) => parseInt(h.substr(k, 2), 16)));
    const cv = document.createElement('canvas');
    cv.width = g.w; cv.height = g.h;
    const ctx = cv.getContext('2d');
    const img = ctx.createImageData(g.w, g.h);
    for (let i = 0; i < g.px.length; i++) { const c = colors[g.px[i]]; img.data.set([c[0], c[1], c[2], 255], i * 4); }
    ctx.putImageData(img, 0, 0);
    cv.style.width = g.w * g.s + 'px';
    cv.style.height = g.h * g.s + 'px';
    document.body.style.background = PALETTES[pal || s.pal || 'verde'][0];
    document.body.appendChild(cv);
    window.ISSUES = g.issues;
    return g;
  }
  window.MINI = { render, PALETTES, scaleFor, ROW };
})();
