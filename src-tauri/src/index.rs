//! Índice de texto completo (Tantivy) sobre la caché local: asunto, remitente, destinatarios,
//! cuerpo y nombres de adjuntos. Insensible a mayúsculas y acentos y con coincidencia por prefijo.
use std::path::Path;
use std::sync::Mutex;

use anyhow::Result;
use tantivy::collector::TopDocs;
use tantivy::directory::MmapDirectory;
use tantivy::query::{BooleanQuery, Occur, PhraseQuery, Query, RangeQuery, RegexQuery, TermQuery};
use tantivy::schema::{
    Field, IndexRecordOption, Schema, TextFieldIndexing, TextOptions, Value, FAST, INDEXED, STORED,
    STRING,
};
use tantivy::tokenizer::{AsciiFoldingFilter, LowerCaser, RemoveLongFilter, SimpleTokenizer, TextAnalyzer};
use tantivy::{doc, Index, IndexReader, IndexWriter, Order, ReloadPolicy, TantivyDocument, Term};

use crate::models::FullMessage;
use crate::search::{Clause, Parsed, SField};

const MAX_BODY: usize = 200_000;

struct Fields {
    id: Field,
    folder: Field,
    subject: Field,
    from: Field,
    to: Field,
    body: Field,
    attachments: Field,
    /// direcciones tal cual (minúsculas), para buscar direcciones y dominios completos
    from_addr: Field,
    to_addr: Field,
    received: Field,
}

pub struct SearchIndex {
    index: Index,
    reader: IndexReader,
    writer: Mutex<IndexWriter>,
    f: Fields,
}

fn analyzer() -> TextAnalyzer {
    TextAnalyzer::builder(SimpleTokenizer::default())
        .filter(RemoveLongFilter::limit(40))
        .filter(LowerCaser)
        .filter(AsciiFoldingFilter)
        .build()
}

fn build_schema() -> (Schema, Fields) {
    let mut sb = Schema::builder();
    let text = TextOptions::default().set_indexing_options(
        TextFieldIndexing::default()
            .set_tokenizer("es")
            .set_index_option(IndexRecordOption::WithFreqsAndPositions),
    );
    let f = Fields {
        id: sb.add_text_field("id", STRING | STORED),
        folder: sb.add_text_field("folder", STRING),
        subject: sb.add_text_field("subject", text.clone()),
        from: sb.add_text_field("from", text.clone()),
        to: sb.add_text_field("to", text.clone()),
        body: sb.add_text_field("body", text.clone()),
        attachments: sb.add_text_field("attachments", text),
        from_addr: sb.add_text_field("from_addr", STRING),
        to_addr: sb.add_text_field("to_addr", STRING),
        received: sb.add_i64_field("received", INDEXED | FAST),
    };
    (sb.build(), f)
}

impl SearchIndex {
    pub fn open(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        let (schema, f) = build_schema();
        let index = match Index::open_or_create(MmapDirectory::open(dir)?, schema.clone()) {
            Ok(i) => i,
            Err(_) => {
                // Esquema incompatible o índice dañado: se reconstruye desde la caché
                std::fs::remove_dir_all(dir)?;
                std::fs::create_dir_all(dir)?;
                Index::open_or_create(MmapDirectory::open(dir)?, schema)?
            }
        };
        index.tokenizers().register("es", analyzer());
        let writer: IndexWriter = index.writer(40_000_000)?;
        let reader = index.reader_builder().reload_policy(ReloadPolicy::Manual).try_into()?;
        Ok(Self { index, reader, writer: Mutex::new(writer), f })
    }

    fn w(&self) -> std::sync::MutexGuard<'_, IndexWriter> {
        self.writer.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn add(&self, msgs: &[(FullMessage, String)]) -> Result<()> {
        let w = self.w();
        for (m, text) in msgs {
            w.delete_term(Term::from_field_text(self.f.id, &m.id));
            let to: Vec<String> = m.to.iter().chain(m.cc.iter()).map(|a| a.full()).collect();
            let atts: Vec<&str> = m.attachments.iter().filter(|a| !a.is_inline).map(|a| a.name.as_str()).collect();
            let body: String = text.chars().take(MAX_BODY).collect();
            let mut d = doc!(
                self.f.id => m.id.as_str(),
                self.f.folder => m.folder_id.as_str(),
                self.f.subject => m.subject.as_str(),
                self.f.from => m.sender.full(),
                self.f.to => to.join(" "),
                self.f.body => body,
                self.f.attachments => atts.join(" "),
                self.f.received => m.received,
                self.f.from_addr => m.sender.email.to_lowercase(),
            );
            for a in m.to.iter().chain(m.cc.iter()).filter(|a| !a.email.is_empty()) {
                d.add_text(self.f.to_addr, a.email.to_lowercase());
            }
            w.add_document(d)?;
        }
        Ok(())
    }

    pub fn delete(&self, ids: &[String]) {
        let w = self.w();
        for id in ids {
            w.delete_term(Term::from_field_text(self.f.id, id));
        }
    }

    /// Cambia la carpeta de un documento existente no es posible sin reindexar: se elimina y el
    /// motor de sincronización lo volverá a indexar en su nueva carpeta.
    pub fn commit(&self) -> Result<()> {
        self.w().commit()?;
        self.reader.reload()?;
        Ok(())
    }

    pub fn clear(&self) -> Result<()> {
        {
            let mut w = self.w();
            w.delete_all_documents()?;
            w.commit()?;
        }
        self.reader.reload()?;
        Ok(())
    }

    pub fn num_docs(&self) -> u64 {
        self.reader.searcher().num_docs()
    }

    fn tokens(&self, text: &str) -> Vec<String> {
        let mut a = analyzer();
        let mut ts = a.token_stream(text);
        let mut out = vec![];
        while ts.advance() {
            out.push(ts.token().text.clone());
        }
        out
    }

    /// Búsqueda de texto (con operadores) en una carpeta o en todas. Ids ordenados por fecha descendente.
    #[cfg(test)]
    pub fn search(&self, text: &str, folder: Option<&str>, limit: usize) -> Result<Vec<String>> {
        let q = crate::models::SearchQuery { text: text.into(), folder: folder.map(String::from), ..Default::default() };
        Ok(self.search_parsed(&crate::search::parse(&q), limit)?.unwrap_or_default())
    }

    fn clause_query(&self, c: &Clause) -> Result<Option<Box<dyn Query>>> {
        let f = &self.f;
        let (text_fields, raw): (Vec<Field>, Vec<Field>) = match c.field {
            SField::All => (vec![f.subject, f.from, f.to, f.body, f.attachments], vec![f.from_addr, f.to_addr]),
            SField::From => (vec![f.from], vec![f.from_addr]),
            SField::To => (vec![f.to], vec![f.to_addr]),
            SField::Subject => (vec![f.subject], vec![]),
            SField::Body => (vec![f.body], vec![]),
            SField::Attachment => (vec![f.attachments], vec![]),
        };
        let toks = self.tokens(&c.text);
        if toks.is_empty() {
            return Ok(None);
        }
        let mut shoulds: Vec<(Occur, Box<dyn Query>)> = vec![];
        // Direcciones y dominios: dentro de las direcciones completas
        let t = c.text.trim().to_lowercase();
        if !c.phrase && (t.contains('@') || (t.contains('.') && !t.ends_with('.'))) {
            let pat = format!(".*{}.*", regex::escape(&t));
            for &rf in &raw {
                shoulds.push((Occur::Should, Box::new(RegexQuery::from_pattern(&pat, rf)?)));
            }
        }
        for &field in &text_fields {
            let q: Box<dyn Query> = if toks.len() > 1 {
                // «juan.perez», «cierre trimestral»: palabras seguidas
                Box::new(PhraseQuery::new(toks.iter().map(|tk| Term::from_field_text(field, tk)).collect()))
            } else if !c.phrase && toks[0].chars().count() >= 2 {
                Box::new(RegexQuery::from_pattern(&format!("{}.*", regex::escape(&toks[0])), field)?)
            } else {
                Box::new(TermQuery::new(Term::from_field_text(field, &toks[0]), IndexRecordOption::Basic))
            };
            shoulds.push((Occur::Should, q));
        }
        Ok(Some(Box::new(BooleanQuery::new(shoulds))))
    }

    /// Ids que cumplen las cláusulas de texto, la carpeta y el intervalo de fechas, por fecha descendente.
    /// None si la búsqueda no tiene texto (solo filtros): entonces se resuelve en SQLite.
    pub fn search_parsed(&self, p: &Parsed, limit: usize) -> Result<Option<Vec<String>>> {
        let mut musts: Vec<(Occur, Box<dyn Query>)> = vec![];
        for c in &p.clauses {
            if let Some(q) = self.clause_query(c)? {
                musts.push((Occur::Must, q));
            }
        }
        if musts.is_empty() {
            return Ok(None);
        }
        if let Some(fid) = &p.q.folder {
            musts.push((
                Occur::Must,
                Box::new(TermQuery::new(Term::from_field_text(self.f.folder, fid), IndexRecordOption::Basic)),
            ));
        }
        if p.q.date_from.is_some() || p.q.date_to.is_some() {
            let lo = p.q.date_from.map_or(std::ops::Bound::Unbounded, std::ops::Bound::Included);
            let hi = p.q.date_to.map_or(std::ops::Bound::Unbounded, std::ops::Bound::Excluded);
            musts.push((Occur::Must, Box::new(RangeQuery::new_i64_bounds("received".into(), lo, hi))));
        }
        let q = BooleanQuery::new(musts);
        let searcher = self.reader.searcher();
        let top = searcher.search(&q, &TopDocs::with_limit(limit).order_by_fast_field::<i64>("received", Order::Desc))?;
        let mut ids = Vec::with_capacity(top.len());
        for (_, addr) in top {
            let d: TantivyDocument = searcher.doc(addr)?;
            if let Some(v) = d.get_first(self.f.id).and_then(|v| v.as_str()) {
                ids.push(v.to_string());
            }
        }
        Ok(Some(ids))
    }
    #[allow(dead_code)]
    pub fn index(&self) -> &Index {
        &self.index
    }
}
