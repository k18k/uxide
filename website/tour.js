// The tour: the editor types, the terminal runs and the phones follow, one screen for each step in index.html.
(function () {
  var tour = document.querySelector('.tour');
  var stage = tour.querySelector('.stage');
  var steps = [].slice.call(tour.querySelectorAll('.step'));
  var ed = document.getElementById('ed'), src = document.getElementById('src'), gut = document.getElementById('gut');
  var trm = document.getElementById('trm'), tabs = document.getElementById('tabs');
  var ticks = document.getElementById('ticks'), cn = document.getElementById('cn'), cc = document.getElementById('cc');
  var stat = document.getElementById('stat'), prev = document.getElementById('prev'), next = document.getElementById('next');
  var ct = document.getElementById('ct'), cp = document.getElementById('cp'), cb = document.getElementById('cb'), edw = stage.querySelector('.edw');
  var files = [].slice.call(document.querySelectorAll('#tree li'));
  var wins = [].slice.call(stage.querySelectorAll('.pw'));
  var RE = /(\/\/.*$|^# .*$|#\[[^\]]*\]|"[^"]*"|\b(?:fn|let|move|pub|async|use|impl|match|for|in|if|mod|trait|final|class|func|import)\b)/gm;
  var calm = matchMedia('(prefers-reduced-motion: reduce)');
  var wide = matchMedia('(min-width: 1280px)'), wider = matchMedia('(min-width: 980px)');
  var chap = document.getElementById('chap'), chapters = [], run = document.getElementById('run'), autoBtn = document.getElementById('auto'), auto = false;
  var note = stage.querySelector('.trmh em');
  var cur = -1, gen = 0, lastFile = '', lastCh = '';
  tour.classList.add('js');
  steps.forEach(function (s) {
    var tick = document.createElement('i'), ch = s.dataset.ch;
    if (chapters.indexOf(ch) < 0) { if (chapters.length) tick.style.marginLeft = '7px'; chapters.push(ch); }
    ticks.appendChild(tick);
  });

  // Runs fn later, unless another step has been shown in the meantime.
  function later(ms, fn) {
    var g = gen;
    setTimeout(function () { if (g === gen) fn(); }, calm.matches ? 0 : ms);
  }

  function textNodes(roots) {
    var out = [];
    roots.forEach(function (root) {
      var walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT), n;
      while ((n = walker.nextNode())) out.push(n);
    });
    return out;
  }

  // Colors keywords, strings and comments.
  function paint(root) {
    textNodes([root]).forEach(function (node) {
      var text = node.nodeValue, last = 0, frag = document.createDocumentFragment(), m;
      RE.lastIndex = 0;
      while ((m = RE.exec(text))) {
        frag.appendChild(document.createTextNode(text.slice(last, m.index)));
        var span = document.createElement('span');
        span.className = m[0][0] === '"' ? 's' : /^[a-z]/.test(m[0]) ? 'k' : 'c';
        span.textContent = m[0];
        frag.appendChild(span);
        last = m.index + m[0].length;
      }
      frag.appendChild(document.createTextNode(text.slice(last)));
      node.parentNode.replaceChild(frag, node);
    });
  }

  // Empties the nodes now and returns a function that types them back in.
  function typer(nodes, done) {
    if (calm.matches || !nodes.length) return function () { done(); };
    var texts = nodes.map(function (n) { return n.nodeValue; });
    var total = texts.join('').length, g = gen;
    var caret = document.createElement('span');
    caret.className = 'caret';
    nodes.forEach(function (n) { n.nodeValue = ''; });
    return function () {
      var dur = Math.max(700, Math.min(2400, total * 11)), start = performance.now(), shown = 0, i = 0, o = 0;
      (function tick(now) {
        if (g !== gen) return;
        var add = Math.min(total, Math.floor((now - start) / dur * total)) - shown;
        while (add > 0) {
          var take = Math.min(texts[i].length - o, add);
          nodes[i].nodeValue += texts[i].substr(o, take);
          o += take; add -= take; shown += take;
          if (o >= texts[i].length && i < nodes.length - 1) { i++; o = 0; }
        }
        nodes[i].parentNode.insertBefore(caret, nodes[i].nextSibling);
        var y = caret.offsetTop;
        if (y > ed.scrollTop + ed.clientHeight - 44) ed.scrollTop = y - ed.clientHeight + 70;
        if (shown < total) requestAnimationFrame(tick);
        else { caret.remove(); done(); }
      })(start);
    };
  }

  // For a step that is saved line by line: each marked line has its time in a film of the phones that has a picture
  // after each reload, and is typed by the clock of that film. So a phone never shows a line that is not there yet.
  var LINE = .6;
  function byFilm(step, done) {
    var marks = [].slice.call(src.querySelectorAll('mark')).map(function (mark) {
      var nodes = textNodes([mark]), texts = nodes.map(function (n) { return n.nodeValue; });
      nodes.forEach(function (n) { n.nodeValue = ''; });
      return { at: mark, nodes: nodes, texts: texts, all: texts.join('').length };
    });
    var g = gen, caret = document.createElement('span');
    caret.className = 'caret';
    function fill(mark, count) {
      mark.nodes.forEach(function (node, i) { node.nodeValue = mark.texts[i].slice(0, Math.max(0, count)); count -= mark.texts[i].length; });
    }
    return function () {
      var film = step.dataset.hot, start = performance.now(), saved = 0, lead = iphone.querySelector('video'), over = (marks.length + 1) * LINE;
      stage.classList.add('plays', 'byline');
      each(function (phone, k, img, video) {
        video.muted = true; video.playbackRate = 1; video.src = address(k, film + '.mp4');
        img.src = address(k, film + '-first.webp');
        video.onplaying = function () { if (g === gen) phone.classList.add('runs'); };
        var started = video.play();
        if (started) started.catch(function () {});
      });
      (function tick() {
        if (g !== gen) return;
        var clock = (performance.now() - start) / 1000;
        // The film, unless it does not come.
        var now = lead.ended ? over : lead.currentTime > 0 || clock < 2 ? lead.currentTime : clock;
        var line = Math.min(marks.length, Math.floor(now / LINE));
        while (saved < line) {
          fill(marks[saved++], 1e9);
          flash(step);
          var row = document.createElement('div');
          row.className = 'o'; row.textContent = 'Reloaded (0.3 s).';
          trm.appendChild(row);
        }
        if (line < marks.length) {
          var mark = marks[line], y = mark.at.offsetTop;
          fill(mark, Math.ceil(mark.all * Math.min(1, (now / LINE - line) / .8)));
          mark.at.appendChild(caret);
          if (y > ed.scrollTop + ed.clientHeight - 60) ed.scrollTop = y - ed.clientHeight / 2;
        } else caret.remove();
        if (now < over - .05) return requestAnimationFrame(tick);
        each(function (phone, k, img, video) {
          video.onplaying = null;
          img.src = address(k, film + '-last.webp');
          (img.decode ? img.decode() : Promise.resolve()).catch(function () {}).then(function () {
            if (g !== gen) return;
            phone.classList.remove('runs');
            if (!k) { load(step); later(150, done); }
          });
        });
      })();
    };
  }

  // Draws something that looks like the QR code `uxide run --preview` prints.
  function qr() {
    var c = document.createElement('canvas'), x = c.getContext('2d'), n = 21, s = 4, seed = 7;
    c.width = c.height = n * s;
    c.style.cssText = 'display:block;margin:10px 0;padding:6px;background:#FAFAF9;border-radius:4px';
    for (var r = 0; r < n; r++) for (var q = 0; q < n; q++) {
      seed = (seed * 73 + 11) % 997;
      var corner = (r < 7 && q < 7) || (r < 7 && q > 13) || (r > 13 && q < 7);
      var rr = r > 13 ? r - 14 : r, qq = q > 13 ? q - 14 : q;
      var on = corner ? (rr === 0 || rr === 6 || qq === 0 || qq === 6 || (rr > 1 && rr < 5 && qq > 1 && qq < 5)) : seed % 2;
      if (on) { x.fillStyle = '#0C0A09'; x.fillRect(q * s, r * s, s, s); }
    }
    return c;
  }

  // Types the new lines of the terminal one after another.
  function terminal(lines, k, done) {
    if (k >= lines.length) return done();
    var line = lines[k], row = document.createElement('div');
    var next = function () { if (stage.dataset.view === 'gallery' && wins[k]) wins[k].classList.add('on'); later(260, function () { terminal(lines, k + 1, done); }); };
    trm.appendChild(row);
    if (line === '@') { row.appendChild(qr()); return next(); }
    if (line[0] === '>') { row.className = 'o'; row.textContent = line.slice(1); return next(); }
    row.className = 'n';
    var text = line.slice(1), g = gen, start = performance.now();
    if (calm.matches) { row.textContent = text; return next(); }
    // By the clock, so that it takes as long as the film beside it also on a slow device.
    (function key() {
      if (g !== gen) return;
      var n = Math.floor((performance.now() - start) / 26);
      row.textContent = text.slice(0, n);
      if (n < text.length) setTimeout(key, 26); else next();
    })();
  }

  // The bar under the terminal fills while a screen plays. Green means it is done.
  function startBar(ms) {
    stage.classList.remove('ready');
    run.style.transition = 'none'; run.style.width = '0';
    void run.offsetWidth;
    if (!calm.matches) run.style.transition = 'width ' + ms + 'ms linear';
    run.style.width = '100%';
  }
  // From where the bar is, until the film ends.
  function stretchBar(ms) {
    run.style.width = run.offsetWidth / run.parentNode.offsetWidth * 100 + '%';
    run.style.transition = 'none'; void run.offsetWidth;
    run.style.transition = 'width ' + ms + 'ms linear'; run.style.width = '100%';
  }
  function finish() {
    var g = gen;
    run.style.transition = 'none'; run.style.width = '100%';
    stage.classList.add('ready');
    // With Auto on, the next screen follows after a pause.
    if (auto) setTimeout(function () {
      if (g !== gen || !auto) return;
      if (cur >= steps.length - 1) { setAuto(false); return; }
      go(cur + 1);
    }, calm.matches ? 4000 : 1600);
  }
  function setAuto(on) {
    auto = on;
    autoBtn.setAttribute('aria-pressed', on ? 'true' : 'false');
    if (on && stage.classList.contains('ready')) finish();
  }

  // The phones. demo-live/shots.sh has filmed every step: `08.mp4` with its first and its last picture. Between two
  // films a phone shows the last picture, so it is never empty and always where the step before has left it.
  var systems = ['ios', 'android'], version = '?' + tour.dataset.shots;
  function address(k, name) { return '/shots/' + systems[k] + '/' + name + version; }
  function each(run) { [iphone, droid].forEach(function (phone, k) { run(phone, k, phone.querySelector('img'), phone.querySelector('video')); }); }
  function shows(step, k) { return step.dataset.film && (!step.dataset.on || step.dataset.on === systems[k]); }
  // What a phone shows when step i begins.
  function before(i, k) {
    while (i-- > 0) if (shows(steps[i], k)) return steps[i].dataset.film + '-last.webp';
    return '01-first.webp';
  }
  function rest(i) {
    each(function (phone, k, img, video) {
      video.onplaying = video.onended = video.ontimeupdate = null;
      video.pause();
      phone.classList.remove('runs', 'hot');
      img.src = address(k, before(i, k));
    });
  }
  // Loads the films of a step: of the one shown, and quietly of the next.
  function load(step) {
    each(function (phone, k, img, video) {
      if (!shows(step, k)) return;
      video.muted = true;
      video.src = address(k, step.dataset.film + '.mp4');
      video.load();
    });
  }
  function fetchAhead(step) {
    if (step && step.dataset.film && !calm.matches) each(function (phone, k) {
      if (!shows(step, k)) return;
      [step.dataset.hot, step.dataset.film].forEach(function (film) {
        if (film) ['.mp4', '-first.webp', '-last.webp'].forEach(function (end) { fetch(address(k, film + end)).catch(function () {}); });
      });
    });
  }
  // The code is saved: the app on both phones changes at once, and somebody uses it. With `length` the films take
  // as long as that, in milliseconds. Calls `done` when both have ended.
  function roll(step, length, done) {
    var g = gen, film = step.dataset.film, left = 0, over = false, longest = 0, says = (step.dataset.says || '').split('|');
    // On a small screen the phones come to the middle for as long as something happens on them.
    var grows = !length && !wider.matches && !calm.matches;
    function end() {
      if (g !== gen || over) return;
      over = true; clearTimeout(guard);
      if (!grows) { later(700, function () { stage.classList.remove('plays'); }); return done(); }
      later(700, function () { stage.classList.remove('big'); later(400, done); });
    }
    if (grows) { middle(); stage.classList.add('big'); }
    // On a larger one they move apart, so that neither covers the other.
    stage.classList.add('plays');
    // A film that does not come must not hold up the tour.
    var guard = setTimeout(end, 9000);
    each(function (phone, k, img, video) {
      if (!shows(step, k)) return;
      left++;
      var gone = false;
      function last() { if (gone || g !== gen) return; gone = true; if (!--left) end(); }
      img.src = address(k, film + '-first.webp');
      video.onplaying = function () {
        if (g !== gen) return;
        if (length && video.duration) video.playbackRate = Math.max(.5, Math.min(4, video.duration * 1000 / length));
        if (!length && video.duration > longest) stretchBar((longest = video.duration) * 1000);
        phone.classList.add('runs');
        img.src = address(k, film + '-last.webp');
      };
      if (!k || step.dataset.on) video.ontimeupdate = function () {
        var at = Math.min(says.length - 1, Math.floor(video.currentTime / video.duration * says.length));
        if (g === gen && says[at]) stage.dataset.screen = 'on ' + says[at];
      };
      video.onended = last;
      var started = video.play();
      // A browser that saves power does not play: then the last picture says it.
      if (started) started.catch(function () { if (g === gen) { img.src = address(k, film + '-last.webp'); last(); } });
    });
    if (!left) end();
  }
  // A ring of light around the phones at the moment of a reload.
  function flash(step) {
    each(function (phone, k) {
      if (step.dataset.on && !shows(step, k)) return;
      phone.classList.remove('hot'); void phone.offsetWidth; phone.classList.add('hot');
    });
  }

  // Where the middle is for both phones when they are large.
  function middle() {
    var w = edw.clientWidth, h = edw.clientHeight, z = Math.max(.8, Math.min(1.5, (h - 24) / 322, (w - 30) / 314));
    stage.style.setProperty('--z', z);
    stage.style.setProperty('--bx', (w / 2 + 76 * z + 5) - (w - 86) + 'px');
    stage.style.setProperty('--bx2', (w / 2 - 76 * z - 5) - (w - 86) + 'px');
    stage.style.setProperty('--by', h / 2 - (h - 171) + 'px');
  }

  function show(i) {
    if (i === cur) return;
    cur = i; gen++;
    var step = steps[i], code = step.querySelector('pre.code'), file = step.dataset.file || '';
    var filmed = !calm.matches && step.dataset.film;
    var lines = (step.dataset.term || '').split('|').filter(Boolean);
    var fresh = lines.filter(function (l) { return /^[+>@]/.test(l); });

    stage.dataset.view = step.dataset.view;
    // The phones stand there from the first step to the last but one, and make room where there is nothing on them.
    stage.dataset.screen = step.dataset.phones === 'off' ? '' : 'on';
    note.dataset.note = step.dataset.note || 'Real screenshots and recordings';
    stage.classList.toggle('heed', 'heed' in step.dataset);
    rest(calm.matches && step.dataset.film ? i + 1 : i);
    if (filmed) load(step);
    stage.classList.remove('big', 'files', 'plays', 'byline');
    wins.forEach(function (w) { w.classList.remove('on'); });
    // The caption panel: number, chapter, title and text of this step.
    cn.textContent = (i < 9 ? '0' : '') + (i + 1);
    cc.textContent = step.dataset.ch + '  ' + (i + 1) + ' / ' + steps.length;
    ct.textContent = step.querySelector('h3').lastChild.nodeValue.trim();
    cp.innerHTML = step.querySelector('p').innerHTML;
    cb.classList.remove('in'); void cb.offsetWidth; cb.classList.add('in');
    [].forEach.call(ticks.children, function (t, j) { t.classList.toggle('d', j <= i); });
    prev.disabled = i === 0;
    next.textContent = i === steps.length - 1 ? 'Create app' : 'Next';
    stat.firstChild.textContent = stat.lastChild.textContent = '';
    steps.forEach(function (s, j) { s.classList.toggle('on', j === i); });

    // Tabs: the files opened so far, the current one active.
    var open = [];
    steps.slice(0, i + 1).forEach(function (s) {
      var f = s.querySelector('pre.code') && s.dataset.file;
      if (f && open.indexOf(f) < 0) open.push(f);
    });
    if (code && open.indexOf(file) < open.length - 3) open.push(open.splice(open.indexOf(file), 1)[0]);
    tabs.textContent = '';
    open.slice(-3).forEach(function (f) {
      var tab = document.createElement('span');
      tab.textContent = f.split('/').pop();
      if (code && f === file) tab.className = 'a';
      tabs.appendChild(tab);
    });

    // The project tree: files appear in the step that creates them.
    files.forEach(function (li) {
      var from = +(li.dataset.from || 0);
      li.hidden = from > i;
      li.classList.toggle('n', from === i && from > 0);
      li.classList.toggle('a', !!code && li.dataset.path === file);
      li.classList.toggle('m', !!code && li.dataset.path === file && from !== i && step.dataset.type !== 'none' && !!code.querySelector('mark'));
    });

    trm.textContent = '';
    lines.forEach(function (l) {
      if (/^[+>@]/.test(l)) return;
      var row = document.createElement('div');
      row.textContent = l;
      trm.appendChild(row);
    });

    // A new chapter opens with its name across the editor.
    var hold = 0;
    if (step.dataset.ch !== lastCh && !calm.matches) {
      chap.firstChild.textContent = 'Chapter ' + (chapters.indexOf(step.dataset.ch) + 1) + ' of ' + chapters.length;
      chap.lastChild.textContent = step.dataset.ch;
      chap.classList.remove('go'); void chap.offsetWidth; chap.classList.add('go');
      hold = 950;
    }
    lastCh = step.dataset.ch;

    var reloads = lines.some(function (l) { return /^>Changed/.test(l); });
    function play() {
      fetchAhead(steps[i + 1]);
      if (reloads && !calm.matches) flash(step);
      if (!filmed || i === 0) return later(i === 0 ? 0 : 400, finish);
      roll(step, 0, finish);
    }
    // How long it takes until the film and with it, for the bar.
    var termTime = 0, frameTime = filmed && i ? 4200 : 400;
    fresh.forEach(function (l) { termTime += /^[>@]/.test(l) ? 260 : l.length * 26 + 260; });
    function runTerminal() { terminal(fresh, 0, play); }

    if (!code) {
      startBar(350 + hold + termTime + frameTime);
      return later(350 + hold, function () {
        // Both phones start while the first commands are typed, and take as long.
        if (i === 0 && filmed) roll(step, termTime, function () {});
        runTerminal();
      });
    }

    src.innerHTML = code.innerHTML;
    paint(src);
    var count = src.textContent.replace(/\n$/, '').split('\n').length, numbers = '';
    for (var n = 1; n <= count; n++) numbers += n + '\n';
    gut.textContent = numbers;
    var first = src.querySelector('mark');
    ed.scrollTop = first ? Math.max(0, first.offsetTop - 48) : 0;
    ed.scrollLeft = 0;

    var mode = step.dataset.type || 'marks';
    // Changed lines look like a diff; in a step that only points at code they are plain highlights.
    src.classList.toggle('hl', mode === 'none');
    if (mode !== 'none') {
      var added = src.querySelectorAll('mark').length, removed = src.querySelectorAll('del').length;
      stat.firstChild.textContent = added ? '+' + added : '';
      stat.lastChild.textContent = removed ? '\u2212' + removed : '';
    }
    var targets = mode === 'none' ? [] : textNodes(mode === 'all' ? [src] : [].slice.call(src.querySelectorAll('mark')));
    var chars = targets.reduce(function (sum, node) { return sum + node.nodeValue.length; }, 0);
    var typeTime = chars && !calm.matches ? Math.max(700, Math.min(2400, chars * 11)) : 0;
    var hot = filmed && step.dataset.hot;
    if (hot) typeTime = (src.querySelectorAll('mark').length + 1) * LINE * 1000;
    var type = hot ? byFilm(step, runTerminal) : typer(targets, runTerminal), wait = 250;
    if (file !== lastFile && !calm.matches) {
      later(hold, function () {
        stage.classList.add('files');
        later(1500, function () { if (!wide.matches) stage.classList.remove('files'); });
      });
      wait = wide.matches ? 500 : 1800;
    }
    lastFile = file;
    startBar(hold + wait + typeTime + termTime + frameTime);
    later(wait + hold, type);
  }

  var waiting = false, start = document.getElementById('tostart'), upward = document.getElementById('totop');
  upward.addEventListener('click', function () {
    setAuto(false);
    document.documentElement.classList.remove('snap');
    scrollTo({ top: 0, behavior: 'instant' });
  });
  start.addEventListener('click', function () { go(0); });
  function onScroll() {
    if (waiting) return;
    waiting = true;
    requestAnimationFrame(function () {
      waiting = false;
      // Somebody who sees a part of the tour may think that this is all of it.
      var from = tour.getBoundingClientRect().top;
      start.classList.toggle('on', from > 12 && from < innerHeight * .95);
      var end = tour.getBoundingClientRect().bottom, inside = from <= 12 && end > innerHeight * .9;
      upward.classList.toggle('in', inside);
      upward.classList.toggle('on', inside || end < innerHeight * .5);
      // The first film, in which the phones start, waits for somebody who sees it.
      if (cur < 0 && tour.getBoundingClientRect().top > innerHeight * 0.7) return;
      var line = innerHeight * 0.5, active = 0;
      steps.forEach(function (s, j) { if (s.getBoundingClientRect().top < line) active = j; });
      show(active);
      // Inside the tour one swipe moves one screen.
      var box = tour.getBoundingClientRect();
      document.documentElement.classList.toggle('snap', box.top < line && box.bottom > line);
    });
  }
  // A tap on the tab bar opens the project tree; a tap on the phone makes it large.
  document.getElementById('bar').addEventListener('click', function () { stage.classList.toggle('files'); });
  // The phone stays small in the corner, clear of the code. A tap brings it to the middle and back.
  var iphone = stage.querySelector('.dev'), droid = iphone.cloneNode(true);
  droid.classList.add('b');
  iphone.parentNode.insertBefore(droid, iphone);
  [iphone, droid].forEach(function (phone) {
    phone.addEventListener('click', function () {
      middle();
      stage.classList.toggle('big');
    });
  });
  function go(k) {
    var target = k >= steps.length ? document.getElementById('start') : steps[Math.max(0, k)];
    scrollTo({ top: target.getBoundingClientRect().top + scrollY, behavior: calm.matches ? 'auto' : 'smooth' });
  }
  autoBtn.addEventListener('click', function () { setAuto(!auto); });
  prev.addEventListener('click', function () { go(cur - 1); });
  next.addEventListener('click', function () { go(cur + 1); });
  addEventListener('scroll', onScroll, { passive: true });
  addEventListener('resize', onScroll);
  onScroll();
})();
var count = 0;
document.getElementById('hadd').addEventListener('click', function () { document.getElementById('hc').textContent = ++count; document.querySelector('.hph').classList.add('tried'); });
document.getElementById('copy').addEventListener('click', function () {
  var button = this, text = 'cargo install uxide-cli\nuxide new my-app\ncd my-app && uxide run web --watch';
  navigator.clipboard.writeText(text).then(function () { button.textContent = 'Copied'; }, function () { button.textContent = 'Select and copy'; });
});
