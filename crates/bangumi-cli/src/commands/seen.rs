use super::*;
use bangumi_view_logic::{episode::batch_seen_selection, watch::collect_episode_for_sort};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EpisodeTarget {
    Number(f64),
    Id(i64),
}

impl EpisodeTarget {
    pub(crate) fn number(value: Option<f64>) -> Result<Self, String> {
        value
            .filter(|n| n.is_finite() && *n >= 0.)
            .map(Self::Number)
            .ok_or_else(|| "集数需要非负数字".into())
    }

    pub(crate) fn id(value: Option<i64>) -> Result<Self, String> {
        value
            .filter(|id| *id > 0)
            .map(Self::Id)
            .ok_or_else(|| "章节 ID 需要正整数".into())
    }

    fn resolve(self, eps: &[Episode]) -> Result<i64, String> {
        let mut matches = eps.iter().filter(|ep| match self {
            Self::Number(n) => ep.sort == n,
            Self::Id(id) => ep.id == id,
        });
        let id = matches
            .next()
            .filter(|ep| ep.id > 0)
            .ok_or("未找到目标章节")?
            .id;
        if matches.next().is_some() {
            return Err("章节不唯一，请通过 get_subject 查询后指定 episode_id".into());
        }
        Ok(id)
    }
}

pub(super) fn mark(
    service: &BgmService,
    subject: i64,
    target: EpisodeTarget,
) -> Result<serde_json::Value, String> {
    require_login(service)?;
    let subject = service.resolve_subject_id(subject);
    let err = |e: bangumi_core::CoreError| e.to_string();
    let record = service.subject_ep(subject).map_err(err)?;
    if record.base.id != subject {
        return Err("条目与章节列表不匹配，未更新进度".into());
    }
    let anchor = target.resolve(record.eps.as_deref().unwrap_or_default())?;
    let progress = service.progress_for_batch(subject).map_err(err)?;
    let episodes = collect_episode_for_sort(&record, &progress);
    let ids = batch_seen_selection(&episodes, anchor);
    if ids.iter().any(|id| *id <= 0) {
        return Err("章节数据不完整，未更新进度".into());
    }
    if let Some(&last) = ids.last() {
        // Use a selected anchor even when the target was already marked.
        service.set_ep_status_batch(last, &ids).map_err(err)?;
        for &id in &ids {
            notify_gui(
                service,
                subject,
                Change::Episode {
                    id,
                    status: EpStatusType::Watched,
                },
            );
        }
    }
    Ok(serde_json::json!({
        "subject_id": subject, "ep_id": anchor, "updated": ids.len(), "ep_ids": ids,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambiguous_numbers_require_a_specific_id() {
        let eps = [7, 8].map(|id| Episode {
            id,
            sort: 1.5,
            ..Default::default()
        });
        assert!(EpisodeTarget::Number(1.5).resolve(&eps).is_err());
        assert_eq!(EpisodeTarget::Id(8).resolve(&eps), Ok(8));
        assert!(EpisodeTarget::Number(8.).resolve(&eps).is_err());
    }
}
