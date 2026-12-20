# Translations

SpiderCraft's interface and the explanations of its checks are written in English (en-US). The
English text is the source; every other language is a translation of it.

| Language | Code | Interface | Checks |
|---|---|---|---|
| English (US) | `en` | the texts in the code | `crates/rules/texts/en.json` |
| Deutsch | `de` | `apps/desktop/texts/de.json` | `crates/rules/texts/de.json` |
| Español | `es` | `apps/desktop/texts/es.json` | `crates/rules/texts/es.json` |
| Français | `fr` | `apps/desktop/texts/fr.json` | `crates/rules/texts/fr.json` |
| Português (Brasil) | `pt` | `apps/desktop/texts/pt.json` | `crates/rules/texts/pt.json` |
| Svenska | `sv` | `apps/desktop/texts/sv.json` | `crates/rules/texts/sv.json` |
| Türkçe | `tr` | `apps/desktop/texts/tr.json` | `crates/rules/texts/tr.json` |
| 日本語 | `ja` | `apps/desktop/texts/ja.json` | `crates/rules/texts/ja.json` |
| 한국어 | `ko` | `apps/desktop/texts/ko.json` | `crates/rules/texts/ko.json` |

## How to edit a translation

- **Interface** (`apps/desktop/texts/<code>.json`): each line is `"English text": "translation"`.
  Change only the right-hand side. The English text on the left is the key the code looks up, so it
  must stay exactly as it is.
- **Checks** (`crates/rules/texts/<code>.json`): each check has `name`, `what` (what it is), `why`
  (why it matters) and `fix` (how to fix it). Keep the check IDs and the four keys.
- Keep everything in braces as it is: `{n}`, `{address}`, `{date}` and the others are filled in by
  the program. They may move within the sentence, but never be translated or removed.
- `\n` is a line break and `“…”` are quotation marks that belong to the text.
- After a change, run `cargo test -p spidercraft-desktop -p spidercraft-rules`. The tests fail if a
  text is missing, if a text that is no longer used is left in a file, or if a translation lacks a
  value in braces that the English has.

## How to add a text or a language

- A new text in the code (`tr("…")`) needs a line in every `apps/desktop/texts/*.json`. The test
  lists the texts that are missing.
- A new language needs its two files, a line in `Language` (`apps/desktop/src/i18n.rs`) and in
  `Lang` (`crates/rules/src/catalogue.rs`), and a flag in `apps/desktop/src/settings.rs`.

## Glossary

The SEO terms below are locked: each is translated the same way everywhere, with the words SEO
professionals in each country use in tools such as Google Search Console, Semrush, Ahrefs and
Screaming Frog. Where they keep the English word, so do we.

| Concept (en-US) | sv | de | es | fr | ja | pt-BR | ko | tr |
|---|---|---|---|---|---|---|---|---|
| address (a URL) | adress | URL | URL | URL | URL | URL | URL | URL |
| crawl (noun) | crawl | Crawl | rastreo | crawl | クロール | rastreamento | 크롤링 | tarama |
| crawl (verb) | crawla | crawlen | rastrear | crawler | クロールする | rastrear | 크롤링하다 | taramak |
| page | sida | Seite | página | page | ページ | página | 페이지 | sayfa |
| website | webbplats | Website | sitio web | site | サイト | site | 사이트 | site |
| internal / external | intern / extern | intern / extern | interno / externo | interne / externe | 内部 / 外部 | interno / externo | 내부 / 외부 | iç / dış |
| start address | startadress | Start-URL | URL de inicio | URL de départ | 開始URL | URL inicial | 시작 URL | başlangıç URL'si |
| subfolder / subdomain | undermapp / underdomän | Unterverzeichnis / Subdomain | subcarpeta / subdominio | sous-répertoire / sous-domaine | サブディレクトリ / サブドメイン | subpasta / subdomínio | 하위 폴더 / 하위 도메인 | alt klasör / alt alan adı |
| inlinks | inlänkar | eingehende Links | enlaces entrantes | liens entrants | 被リンク | links de entrada | 인바운드 링크 | gelen linkler |
| outlinks | utlänkar | ausgehende Links | enlaces salientes | liens sortants | 発リンク | links de saída | 아웃바운드 링크 | giden linkler |
| broken link | trasig länk | defekter Link | enlace roto | lien cassé | リンク切れ | link quebrado | 깨진 링크 | kırık link |
| anchor text (link text) | länktext | Ankertext | texto ancla | texte d'ancre | アンカーテキスト | texto âncora | 앵커 텍스트 | anchor text |
| nofollow / noindex | nofollow / noindex | nofollow / noindex | nofollow / noindex | nofollow / noindex | nofollow / noindex | nofollow / noindex | nofollow / noindex | nofollow / noindex |
| redirect | omdirigering | Weiterleitung | redirección | redirection | リダイレクト | redirecionamento | 리디렉션 | yönlendirme |
| redirect chain / loop | omdirigeringskedja / -slinga | Weiterleitungskette / -schleife | cadena / bucle de redirecciones | chaîne / boucle de redirections | リダイレクトチェーン / ループ | cadeia / loop de redirecionamentos | 리디렉션 체인 / 루프 | yönlendirme zinciri / döngüsü |
| response code | svarskod | Statuscode | código de estado | code de statut | ステータスコード | código de status | 상태 코드 | durum kodu |
| response time | svarstid | Antwortzeit | tiempo de respuesta | temps de réponse | 応答時間 | tempo de resposta | 응답 시간 | yanıt süresi |
| response headers | svarshuvuden | HTTP-Header | cabeceras HTTP | en-têtes HTTP | HTTPヘッダー | cabeçalhos HTTP | HTTP 헤더 | HTTP başlıkları |
| security headers | säkerhetshuvuden | Sicherheits-Header | cabeceras de seguridad | en-têtes de sécurité | セキュリティヘッダー | cabeçalhos de segurança | 보안 헤더 | güvenlik başlıkları |
| canonical | kanonisk länk | Canonical | canonical | canonical | canonical | canonical | canonical | canonical |
| indexable / non-indexable | kan indexeras / kan inte indexeras | indexierbar / nicht indexierbar | indexable / no indexable | indexable / non indexable | インデックス可能 / インデックス不可 | indexável / não indexável | 색인 가능 / 색인 불가 | indekslenebilir / indekslenemez |
| robots directives | robotdirektiv | Robots-Direktiven | directivas robots | directives robots | robotsディレクティブ | diretivas robots | robots 지시어 | robots direktifleri |
| robots.txt, hreflang, sitemap (XML) | robots.txt, hreflang, sitemap | robots.txt, hreflang, Sitemap | robots.txt, hreflang, sitemap | robots.txt, hreflang, sitemap | robots.txt、hreflang、XMLサイトマップ | robots.txt, hreflang, sitemap | robots.txt, hreflang, 사이트맵 | robots.txt, hreflang, site haritası |
| title (tag) | titel | Title | title | title | タイトル | title | 타이틀 | title |
| meta description | beskrivning | Meta Description | meta description | meta description | メタディスクリプション | meta description | 메타 디스크립션 | meta description |
| heading (H1–H4) | rubrik | Überschrift | encabezado | balise Hn | 見出し | heading | 헤딩 | başlık |
| alt text | alt-text | Alt-Text | texto alternativo (alt) | texte alternatif (alt) | alt属性 | texto alternativo (alt) | 대체 텍스트(alt) | alt metni |
| structured data | strukturerad data | strukturierte Daten | datos estructurados | données structurées | 構造化データ | dados estruturados | 구조화된 데이터 | yapılandırılmış veri |
| Open Graph | Open Graph | Open Graph | Open Graph | Open Graph | OGP (Open Graph) | Open Graph | Open Graph | Open Graph |
| duplicate content | identiska sidor | Duplicate Content | contenido duplicado | contenu dupliqué | 重複コンテンツ | conteúdo duplicado | 중복 콘텐츠 | kopya içerik |
| thin content | lite text | Thin Content | contenido escaso | contenu pauvre | 薄いコンテンツ | conteúdo raso | 얇은 콘텐츠 | zayıf içerik |
| soft 404 | mjuk 404 | Soft 404 | soft 404 | soft 404 | ソフト404 | soft 404 | 소프트 404 | soft 404 |
| mixed content | blandat innehåll | Mixed Content | contenido mixto | contenu mixte | 混合コンテンツ | conteúdo misto | 혼합 콘텐츠 | karma içerik |
| pagination | sidnumrering | Paginierung | paginación | pagination | ページネーション | paginação | 페이지네이션 | sayfalama |
| click depth | klick från start | Klicktiefe | profundidad de clics | profondeur de clic | クリック深度 | profundidade de cliques | 클릭 깊이 | tıklama derinliği |
| search preview (snippet) | sökförhandsvisning | SERP-Vorschau | vista previa en la SERP | aperçu SERP | 検索結果プレビュー | prévia na SERP | SERP 미리보기 | SERP önizlemesi |
| user agent | webbläsarnamn | User-Agent | user agent | user-agent | ユーザーエージェント | user agent | 사용자 에이전트 | user agent |
| regular expression | reguljärt uttryck | regulärer Ausdruck (Regex) | expresión regular | expression régulière | 正規表現 | expressão regular | 정규식 | düzenli ifade (regex) |
| accessibility | tillgänglighet | Barrierefreiheit | accesibilidad | accessibilité | アクセシビリティ | acessibilidade | 접근성 | erişilebilirlik |
| check | kontroll | Prüfung | comprobación | vérification | チェック | verificação | 검사 | kontrol |
| finding | fynd | Befund | hallazgo | constat | 検出項目 | ocorrência | 발견 항목 | bulgu |
| error / warning / opportunity | fel / varning / möjlighet | Fehler / Warnung / Hinweis | error / advertencia / oportunidad | erreur / avertissement / opportunité | エラー / 警告 / 改善の機会 | erro / aviso / oportunidade | 오류 / 경고 / 개선 기회 | hata / uyarı / fırsat |
| priority high / medium / low | hög / medel / låg | hoch / mittel / niedrig | alta / media / baja | haute / moyenne / basse | 高 / 中 / 低 | alta / média / baixa | 높음 / 보통 / 낮음 | yüksek / orta / düşük |
| site health | webbplatsens hälsa | Website-Zustand | salud del sitio | santé du site | サイトヘルス | saúde do site | 사이트 상태 | site sağlığı |
| segment | segment | Segment | segmento | segment | セグメント | segmento | 세그먼트 | segment |
| export | exportera | exportieren | exportar | exporter | エクスポート | exportar | 내보내기 | dışa aktar |

## Notes on the choices

- **"Address" becomes "URL".** The English and Swedish texts say "address" on purpose, to be
  understood by people who don't work with SEO. In German, Spanish, French, Japanese, Portuguese,
  Korean and Turkish, "URL" is the word every SEO tool and Search Console uses, and the local words
  for "address" sound odd, so the translations say URL.
- **English kept by industry habit:** *canonical*, *noindex*, *nofollow*, *hreflang*, *robots.txt*,
  *soft 404*, *Open Graph*, *user agent* and *meta description* stay in English in every language.
  German also keeps *Crawl*, *Title*, *Duplicate Content*, *Thin Content* and *Mixed Content*, and
  French keeps *crawl*/*crawler* and *title*, as their SEO communities do. Spanish, Portuguese and
  Turkish keep *title*, and Turkish keeps *anchor text* and says *link* rather than *bağlantı*.
- **Japanese** uses katakana for most terms (クロール, リダイレクト, ステータスコード). Inlinks and
  outlinks are 被リンク and 発リンク, as Japanese SEO writing calls them; "alt text" is alt属性;
  Open Graph is often called OGP in Japan, so both are given where there is room.
- **Korean** writes most terms in hangul as they are pronounced (크롤링, 리디렉션, 캐노니컬 is avoided
  in favour of the tag name *canonical*, which Korean SEO guides and Google's Korean help keep).
- **Opportunity** has no settled word in German: *Chance* sounds like marketing, so we use *Hinweis*
  (notice), which Semrush's German interface uses for the same level.
- **Site health** follows what Semrush shows in each language, which is what most users there know.
- **Finding** has no single standard. The words chosen are the ones auditors use in each language:
  *Befund*, *hallazgo*, *constat*, 検出項目, *ocorrência*, 발견 항목 and *bulgu*.
- **Turkish** has no settled word for *thin content*; *zayıf içerik* is the most common in Turkish
  SEO writing. *Soft 404* has no Turkish form at all and stays in English.
- **Numbers** follow each language: 1,234.5 in English, Japanese and Korean; 1.234,5 in German,
  Spanish, Portuguese and Turkish; 1 234,5 in French and Swedish. CSV files use semicolons where the
  decimal sign is a comma, as Excel in those languages expects.
