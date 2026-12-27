use super::*;
use std::collections::{HashSet, VecDeque};

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Direction {
    In,
    Out,
    Both,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Basis {
    Authored,
    Structural,
    Derived,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Connections {
    id: String,
    direction: Option<Direction>,
    predicate: Option<String>,
    basis: Option<Basis>,
    #[serde(default)]
    include_proposed: bool,
    limit: Option<usize>,
    depth: Option<usize>,
    budget: Option<usize>,
}

pub(super) fn connections(db: &Connection, mut input: Value) -> Result<Value> {
    let (offset, prefix) = super::cursor(db, &mut input)?;
    let input: Connections =
        serde_json::from_value(input).map_err(|_| invalid("invalid query fields"))?;
    nonblank(&input.id)?;
    let limit = bounded(input.limit, 20)?;
    let depth = input.depth.unwrap_or(1);
    if !(1..=3).contains(&depth) {
        return Err(invalid("depth must be between 1 and 3"));
    }
    let mut remaining = input.budget.unwrap_or(500);
    if !(1..=500).contains(&remaining) {
        return Err(invalid("budget must be between 1 and 500"));
    }
    let (incoming, outgoing) = match input.direction.unwrap_or(Direction::Both) {
        Direction::In => (true, false),
        Direction::Out => (false, true),
        Direction::Both => (true, true),
    };
    let basis = input.basis.map(|b| match b {
        Basis::Authored => "authored",
        Basis::Structural => "structural",
        Basis::Derived => "derived",
    });
    if let Some(predicate) = &input.predicate {
        nonblank(predicate)?;
    }
    let root: String = db
        .query_row(
            &format!(
                "{VISIBILITY}
        SELECT c.live_id FROM canonical c JOIN visible v ON v.id=c.id
        JOIN public p ON p.id=c.live_id WHERE c.id=?1"
            ),
            [&input.id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(missing)?;
    let lineage = ancestry("(SELECT conversation_id FROM messages WHERE id=?1)", "NULL");
    let sql = format!("{VISIBILITY}{lineage}, local(id) AS (
        SELECT id FROM canonical WHERE live_id=?1
    ), origins AS (
        SELECT o.id,json_extract(r.metadata,'$.derived_from') AS legacy,r.metadata
        FROM public o JOIN revisions r ON r.id=o.current_revision WHERE o.kind IN ('source','excerpt')
    ), provenance(id,legacy,target) AS (
        SELECT id,legacy,legacy FROM origins WHERE legacy IS NOT NULL AND (id=?1 OR legacy IN local)
        UNION
        SELECT o.id,o.legacy,c.value FROM origins o JOIN json_each(o.metadata,'$.capture_ids') c
        WHERE c.type='text' AND (o.id=?1 OR c.value IN local)
    ), edges(id,subject,predicate,target,basis,label,inverse_label,symmetric,review_state,qualifiers,valid_from,valid_to,origin_actor,reviewer,recorded_sequence,revision_id,pinned_revision) AS (
        SELECT l.id,l.subject,l.predicate,l.target,'authored',p.label,p.inverse_label,p.symmetric,l.review_state,l.qualifiers,l.valid_from,l.valid_to,l.origin_actor,l.reviewer,l.recorded_sequence,NULL,NULL
        FROM relations l JOIN predicates p ON p.key=l.predicate JOIN visible o ON o.id=l.id AND o.kind='concept'
        WHERE (?5 IS NULL OR ?5='authored') AND l.retired_sequence IS NULL
            AND (?6 OR l.review_state='accepted') AND (l.subject IN local OR l.target IN local)
        UNION ALL SELECT b.id,b.id,'part_of',b.parent_id,'structural','part of','contains',0,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL FROM blocks b WHERE b.id=?1 OR b.parent_id=?1
        UNION ALL SELECT m.id,m.id,'part_of',m.conversation_id,'structural','part of','contains',0,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL FROM messages m WHERE m.id=?1 OR m.conversation_id=?1
        UNION ALL SELECT a.id || ':ancestor',a.id,'ancestor',a.ancestor_id,'structural','has captured ancestor','has captured descendant',0,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL FROM ancestry a WHERE a.id=?1 OR a.ancestor_id=?1
        UNION ALL SELECT a.id,a.id,'anchor',r.object_id,'structural','anchors to','anchored by',0,NULL,NULL,NULL,NULL,NULL,NULL,NULL,r.id,NULL FROM anchors a JOIN revisions r ON r.id=a.target_revision WHERE a.id=?1 OR r.object_id IN local
        UNION ALL SELECT p.id || CASE WHEN p.target=p.legacy THEN ':origin' ELSE ':origin:' || p.target END,
            p.id,'derived_from',p.target,'structural','derived from','source of',0,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL FROM provenance p
        UNION ALL SELECT s.revision_id || ':' || s.start_byte,o.id,'mentions',s.target_id,'derived','mentions','mentioned by',0,NULL,NULL,NULL,NULL,NULL,NULL,NULL,s.revision_id,s.pinned_revision
            FROM spans s JOIN public o ON o.current_revision=s.revision_id WHERE o.id=?1 OR s.target_id IN local
    ), mapped AS (
        SELECT e.*,
            CASE WHEN e.symmetric THEN min(s.live_id,t.live_id) ELSE s.live_id END AS src,
            CASE WHEN e.symmetric THEN max(s.live_id,t.live_id) ELSE t.live_id END AS dst
        FROM edges e JOIN visible sv ON sv.id=e.subject JOIN visible tv ON tv.id=e.target
        JOIN canonical s ON s.id=e.subject JOIN canonical t ON t.id=e.target
        JOIN public ps ON ps.id=s.live_id JOIN public pt ON pt.id=t.live_id
        WHERE (?4 IS NULL OR e.predicate=?4) AND (?5 IS NULL OR e.basis=?5)
    ), ranked AS (
        SELECT e.*, row_number() OVER identity AS representative,
            json_group_array(id) OVER (identity ROWS BETWEEN UNBOUNDED PRECEDING AND UNBOUNDED FOLLOWING) AS ids
        FROM mapped e
        WHERE ((?2 AND dst=?1) OR (?3 AND src=?1) OR (symmetric AND (src=?1 OR dst=?1)))
        WINDOW identity AS (PARTITION BY basis, CASE WHEN basis!='authored' THEN id END,
            src,dst,predicate,qualifiers,coalesce(valid_from,''),coalesce(valid_to,'')
            ORDER BY (review_state='accepted') DESC,id)
    ) SELECT e.id,e.src,e.predicate,e.dst,e.basis,
        CASE WHEN e.symmetric=0 AND e.dst=?1 AND e.src!=?1 THEN e.inverse_label ELSE e.label END,
        e.symmetric=0 AND e.dst=?1 AND e.src!=?1,e.review_state,e.qualifiers,e.valid_from,e.valid_to,e.origin_actor,e.reviewer,e.recorded_sequence,
        CASE WHEN e.src=?1 THEN e.dst ELSE e.src END,e.ids,e.revision_id,e.pinned_revision,e.target
    FROM ranked e WHERE representative=1 ORDER BY e.id,e.basis LIMIT ?7");
    let mut stmt = db.prepare(&sql)?;
    let mut visited = HashSet::from([root.clone()]);
    let mut frontier = VecDeque::from([(root, Vec::<usize>::new())]);
    let mut seen_edges = HashSet::new();
    let mut edges: Vec<(Value, Vec<usize>)> = Vec::new();
    let mut exhausted = false;
    'bfs: while let Some((node, path)) = frontier.pop_front() {
        let mut adjacent = stmt.query(params![
            node,
            incoming,
            outgoing,
            input.predicate,
            basis,
            input.include_proposed,
            remaining + 1
        ])?;
        while let Some(row) = adjacent.next()? {
            if remaining == 0 {
                exhausted = true;
                break 'bfs;
            }
            // A projected relationship is one hop, regardless of its original assertion count.
            remaining -= 1;
            let id: String = row.get(0)?;
            let basis: String = row.get(4)?;
            if !seen_edges.insert((id.clone(), basis.clone())) {
                continue;
            }
            let hop = path.len() + 1;
            let other: String = row.get(14)?;
            let mut edge = json!({"id":id,"subject":row.get::<_,String>(1)?,"predicate":row.get::<_,String>(2)?,
                "target":row.get::<_,String>(3)?,"basis":basis,"label":row.get::<_,String>(5)?,"inverse":row.get::<_,bool>(6)?,
                "review_state":row.get::<_,Option<String>>(7)?,"valid_from":row.get::<_,Option<String>>(9)?,"valid_to":row.get::<_,Option<String>>(10)?,
                "origin_actor":row.get::<_,Option<String>>(11)?,"reviewer":row.get::<_,Option<String>>(12)?,"recorded_sequence":row.get::<_,Option<i64>>(13)?,
                "other_id":other,"depth":hop});
            if let Some(qualifiers) = row.get::<_, Option<String>>(8)?.filter(|v| !v.is_empty()) {
                edge["qualifiers"] = stored(&qualifiers)?;
            }
            if basis == "authored" {
                edge["edge_ids"] = stored(&row.get::<_, String>(15)?)?;
            }
            if let Some(revision) = row.get::<_, Option<String>>(16)? {
                edge["revision_id"] = json!(revision);
                edge["pinned_revision"] = json!(row.get::<_, Option<String>>(17)?);
                if !edge["pinned_revision"].is_null() {
                    edge["live_target"] = edge["target"].take();
                    edge["target"] = json!(row.get::<_, String>(18)?);
                }
            }
            let mut path = path.clone();
            path.push(edges.len());
            if hop < depth && visited.insert(other.clone()) {
                frontier.push_back((other, path.clone()));
            }
            edges.push((edge, path));
        }
    }

    let mut order: Vec<_> = (0..edges.len()).collect();
    order.sort_unstable_by_key(|&i| {
        let (edge, path) = &edges[i];
        (path.len(), edge["id"].as_str(), edge["basis"].as_str())
    });
    let end = offset.saturating_add(limit).min(order.len());
    let mut items = Vec::new();
    let mut objects = Vec::new();
    let mut shown_objects = HashSet::new();
    let mut hydrated = HashSet::new();
    for &index in order.get(offset..end).unwrap_or_default() {
        let path = edges[index].1.clone();
        let mut steps = Vec::with_capacity(path.len());
        for i in path {
            let edge = &mut edges[i].0;
            if hydrated.insert(i) && edge["basis"] == "authored" {
                evidence(db, edge)?;
            }
            steps.push(edge.clone());
        }
        let mut item = edges[index].0.clone();
        item["path"] = json!(steps);
        let id = item["other_id"].as_str().unwrap_or_default();
        if shown_objects.insert(id.to_owned()) {
            let mut object = db.query_row(
                &format!(
                    "{VISIBILITY} SELECT {HIT}
                FROM public o JOIN revisions r ON r.id=o.current_revision WHERE o.id=?1"
                ),
                [id],
                hit,
            )?;
            object["depth"] = item["depth"].clone();
            if object["kind"] == "excerpt" {
                locator(db, id, &mut object)?;
            } else if object["kind"] == "message" {
                object["conversation_id"] = object["parent_id"].clone();
            }
            objects.push(object);
        }
        items.push(item);
    }
    objects.sort_unstable_by(|a, b| {
        (a["depth"].as_u64(), a["id"].as_str()).cmp(&(b["depth"].as_u64(), b["id"].as_str()))
    });
    let next_cursor = (end < order.len()).then(|| format!("{prefix}{end}"));
    Ok(
        json!({"items":items,"objects":objects,"truncated":next_cursor.is_some() || exhausted,
        "next_cursor":next_cursor,"reason":exhausted.then_some("budget_exhausted")}),
    )
}

fn evidence(db: &Connection, edge: &mut Value) -> Result<()> {
    let ids = edge["edge_ids"].to_string();
    let mut evidence = rows(db, &format!("{VISIBILITY}
        SELECT e.revision_id,e.stance,e.excerpt_id,r.object_id,e.relation_id,c.live_id,
            o.current_revision!=e.revision_id,r.author,l.origin_actor,l.reviewer
        FROM evidence e JOIN revisions r ON r.id=e.revision_id
        JOIN visible original ON original.id=r.object_id JOIN canonical c ON c.id=r.object_id
        JOIN public o ON o.id=c.live_id LEFT JOIN public x ON x.id=e.excerpt_id
        JOIN relations l ON l.id=e.relation_id
        WHERE e.relation_id IN (SELECT value FROM json_each(?1)) AND (e.excerpt_id IS NULL OR x.id IS NOT NULL)
        ORDER BY e.revision_id,e.stance,e.relation_id LIMIT ?2"), params![ids,MAX+1], |r| {
        Ok(json!({"revision_id":r.get::<_,String>(0)?,"stance":r.get::<_,String>(1)?,"excerpt_id":r.get::<_,Option<String>>(2)?,
            "object_id":r.get::<_,String>(3)?,"edge_id":r.get::<_,String>(4)?,"live_id":r.get::<_,String>(5)?,
            "stale":r.get::<_,bool>(6)?,"author":r.get::<_,String>(7)?,"origin_actor":r.get::<_,String>(8)?,"reviewer":r.get::<_,Option<String>>(9)?}))
    })?;
    edge["evidence_truncated"] = json!(evidence.len() > MAX);
    evidence.truncate(MAX);
    for entry in &mut evidence {
        if let Some(id) = entry["excerpt_id"].as_str() {
            let mut excerpt = db.query_row(
                &format!(
                    "{VISIBILITY} SELECT {HIT}
                FROM public o JOIN revisions r ON r.id=o.current_revision WHERE o.id=?1"
                ),
                [id],
                hit,
            )?;
            locator(db, id, &mut excerpt)?;
            entry["excerpt"] = excerpt;
        }
    }
    edge["evidence"] = json!(evidence);
    Ok(())
}
