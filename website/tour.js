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
  var wide = matchMedia('(min-width: 1280px)');
  var chap = document.getElementById('chap'), chapters = [], run = document.getElementById('run'), autoBtn = document.getElementById('auto'), auto = false;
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
      var dur = Math.max(700, Math.min(3400, total * 13)), start = performance.now(), shown = 0, i = 0, o = 0;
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
    var text = line.slice(1), n = 0;
    (function key() {
      row.textContent = text.slice(0, n);
      if (n++ < text.length) later(26, key); else next();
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

  // The pictures of both phones for `08-1`, made by demo-live/shots.sh.
  function address(frame) {
    var name = frame.split(' ')[0];
    return ['/shots/ios/' + name + '.webp', '/shots/android/' + name + '.webp'];
  }
  // What moves is a film, for which the last picture waits. It is loaded in the step that shows it.
  function films(run) {
    [iphone, droid].forEach(function (phone, k) { run(phone, phone.querySelector('video'), ['ios', 'android'][k]); });
  }
  function load(film) {
    films(function (phone, video, system) {
      phone.classList.remove('runs');
      if (!film) return video.pause();
      video.muted = true;
      video.src = '/shots/' + system + '/' + film + '.mp4';
      video.load();
    });
  }
  function roll(last) {
    var g = gen;
    films(function (phone, video) {
      video.onplaying = function () { if (g === gen) { phone.classList.add('runs'); phone.querySelector('img').src = address(last)[phone === iphone ? 0 : 1]; } };
      video.onended = function () { if (g === gen) phone.classList.remove('runs'); };
      var started = video.play();
      // A browser that saves power does not play: the last picture says the same.
      if (started) started.catch(function () { if (g === gen) phone.querySelector('img').src = address(last)[phone === iphone ? 0 : 1]; });
    });
  }
  function picture(frame) {
    var at = address(frame);
    iphone.querySelector('img').src = at[0];
    droid.querySelector('img').src = at[1];
    stage.dataset.screen = frame;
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
    var frames = (step.dataset.frames || '').split('|').filter(Boolean);
    var film = !calm.matches && step.dataset.film, seconds = +step.dataset.seconds * 1000;
    var lines = (step.dataset.term || '').split('|').filter(Boolean);
    var fresh = lines.filter(function (l) { return /^[+>@]/.test(l); });

    stage.dataset.view = step.dataset.view;
    stage.dataset.screen = '';
    load(film);
    // The phones are there from the beginning, before there is an app.
    if (i < 2 && !calm.matches) picture(frames[0]);
    stage.classList.remove('big', 'files');
    wins.forEach(function (w) { w.classList.remove('on'); });
    // The caption panel: number, chapter, title and text of this step.
    cn.textContent = (i < 9 ? '0' : '') + (i + 1);
    cc.textContent = step.dataset.ch + '  ' + (i + 1) + ' / ' + steps.length;
    ct.textContent = step.querySelector('h3').lastChild.nodeValue.trim();
    cp.innerHTML = step.querySelector('p').innerHTML;
    cb.classList.remove('in'); void cb.offsetWidth; cb.classList.add('in');
    [].forEach.call(ticks.children, function (t, j) { t.classList.toggle('d', j <= i); });
    prev.disabled = i === 0;
    next.textContent = i === steps.length - 1 ? 'Create your app' : 'Next';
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

    // So that the phones do not wait for the network between two pictures.
    frames.forEach(function (f) { address(f).forEach(function (src) { new Image().src = src; }); });

    var last = frames.length - 1, frameTime = frames.length && !calm.matches ? 300 + (film ? seconds : last * 1100) + 500 : 0;
    function play() {
      if (film) {
        later(300, function () { picture(frames[0]); roll(frames[last]); });
      } else {
        frames.forEach(function (f, k) {
          if (calm.matches && k < last) return;
          later(300 + k * 1100, function () { picture(f); });
        });
      }
      later(frameTime, finish);
    }
    // How long this screen will play, for the bar.
    var termTime = 0;
    fresh.forEach(function (l) { termTime += /^[>@]/.test(l) ? 260 : l.length * 26 + 260; });
    function runTerminal() { terminal(fresh, 0, play); }

    if (!code) { startBar(350 + hold + termTime + frameTime); return later(350 + hold, runTerminal); }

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
    var typeTime = chars && !calm.matches ? Math.max(700, Math.min(3400, chars * 13)) : 0;
    var type = typer(targets, runTerminal), wait = 250;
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

  var waiting = false;
  function onScroll() {
    if (waiting) return;
    waiting = true;
    requestAnimationFrame(function () {
      waiting = false;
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
document.getElementById('hadd').addEventListener('click', function () { document.getElementById('hc').textContent = ++count; });
document.getElementById('copy').addEventListener('click', function () {
  var button = this, text = 'cargo install uxide-cli\nuxide new my-app\ncd my-app && uxide run web --watch';
  navigator.clipboard.writeText(text).then(function () { button.textContent = 'Copied'; }, function () { button.textContent = 'Select and copy'; });
});
