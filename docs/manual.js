const all = (selector, parent = document) => [...parent.querySelectorAll(selector)];
const byId = id => document.getElementById(id);
const chapters = all('article section');
const contents = byId('contents');
const links = all('nav a', contents);
const narrow = matchMedia('(max-width: 900px)');
const query = byId('query');
const results = byId('results');
const filter = byId('filter');
const groups = all('.keygroup');

function setMenu() {
  contents.open = !narrow.matches;
}
setMenu();
narrow.addEventListener('change', setMenu);

function markChapter() {
  const offset = narrow.matches ? 164 : 124;
  const next = chapters.findIndex(section => section.getBoundingClientRect().top > offset);
  const link = links[next === -1 ? links.length - 1 : Math.max(next - 1, 0)];
  if (link.hasAttribute('aria-current')) return;
  links.forEach(item => item.removeAttribute('aria-current'));
  link.setAttribute('aria-current', 'location');
  if (!narrow.matches) {
    const top = link.getBoundingClientRect().top - contents.getBoundingClientRect().top;
    if (top < 0 || top + link.offsetHeight > contents.clientHeight) {
      contents.scrollTop += top - contents.clientHeight / 2;
    }
  }
}
markChapter();
addEventListener('scroll', markChapter, {passive: true});
addEventListener('resize', markChapter);

const normalize = value => value.toLowerCase().replace(/\s*\+\s*/g, '+').replace(/\s+/g, ' ').trim();
const terms = value => normalize(value).split(' ').filter(Boolean);
const matches = (text, words) => words.every(word => text.includes(word));
const rowText = row => [...row.cells].map(cell => cell.textContent).join(' ');
const topics = [];
for (const chapter of chapters) {
  const title = chapter.querySelector('h2').textContent;
  topics.push({id: chapter.id, title, text: normalize(title)});
  for (const heading of all('h3', chapter)) {
    heading.id = chapter.id + '-' + heading.textContent.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/-$/, '');
    let text = heading.textContent;
    for (let next = heading.nextElementSibling; next && next.tagName !== 'H3'; next = next.nextElementSibling) {
      text += ' ' + (next.tagName === 'TABLE' ? all('tbody tr', next).map(rowText).join(' ') : next.textContent);
    }
    topics.push({id: heading.id, title: heading.textContent, chapter: title, text: normalize(text)});
  }
}

function searchManual() {
  const words = terms(query.value);
  results.hidden = !words.length;
  if (results.hidden) return;
  if (narrow.matches) contents.open = false;
  const found = topics.filter(topic => matches(topic.text, words));
  found.sort((a, b) => Number(matches(normalize(b.title), words)) - Number(matches(normalize(a.title), words)));
  results.replaceChildren();
  if (!found.length) {
    const empty = document.createElement('p');
    empty.textContent = 'No matching topics. Try a shorter phrase or key combination.';
    results.append(empty);
  }
  for (const topic of found) {
    const link = document.createElement('a');
    link.href = '#' + topic.id;
    link.textContent = topic.title;
    if (topic.chapter) {
      const small = document.createElement('small');
      small.textContent = topic.chapter;
      link.append(small);
    }
    results.append(link);
  }
}
query.addEventListener('input', searchManual);
query.addEventListener('focus', searchManual);
query.addEventListener('click', searchManual);
query.addEventListener('keydown', event => {
  const first = results.querySelector('a');
  if (results.hidden || !first) return;
  if (event.key === 'Enter') first.click();
  if (event.key === 'ArrowDown') {
    event.preventDefault();
    first.focus();
  }
});
results.addEventListener('keydown', event => {
  if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
    event.preventDefault();
    const next = event.key === 'ArrowUp' ? event.target.previousElementSibling || query : event.target.nextElementSibling;
    next?.focus();
  }
});
document.addEventListener('keydown', event => {
  if (event.key === 'Escape') {
    if (results.contains(event.target)) query.focus();
    results.hidden = true;
    setMenu();
  }
});
document.addEventListener('click', event => {
  if (!event.target.closest('.lookup') || event.target.closest('a')) results.hidden = true;
  if (!event.target.closest('summary') && narrow.matches) contents.open = false;
});
document.addEventListener('focusin', event => {
  if (!event.target.closest('.lookup')) results.hidden = true;
  if (narrow.matches && !contents.contains(event.target)) contents.open = false;
});

function filterKeys() {
  const words = terms(filter.value);
  let count = 0;
  for (const group of groups) {
    const name = normalize(group.querySelector('h3').textContent);
    const before = count;
    for (const row of all('tbody tr', group)) {
      const keys = all('kbd', row).map(key => normalize(key.textContent));
      const text = normalize(rowText(row));
      row.hidden = !words.every(word => {
        if (word.length === 1 || word.includes('+') || /^f\d+$/.test(word)) return keys.includes(word);
        return text.includes(word) || (name === 'walkthrough' && word === 'walkthrough')
          || (name.startsWith('classic') && word === 'classic');
      });
      if (!row.hidden) count++;
    }
    group.hidden = count === before;
  }
  byId('matches').textContent = !words.length ? '' : count ? count + (count === 1 ? ' match' : ' matches') : 'No matches. Try a key, tool or view name.';
}
filter.addEventListener('input', filterKeys);
document.addEventListener('click', event => {
  if (event.target.closest('a[href^="#shortcuts"]')) {
    filter.value = '';
    filterKeys();
  }
});
byId('print').addEventListener('click', () => {
  document.body.classList.add('keys-only');
  window.print();
});
addEventListener('afterprint', () => document.body.classList.remove('keys-only'));
document.querySelector('.lookup').hidden = false;
document.querySelector('.filters').hidden = false;
