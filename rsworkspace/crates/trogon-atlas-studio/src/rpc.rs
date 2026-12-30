use axum::{
    body::{to_bytes, Body},
    extract::{Request, State},
    http::{header, HeaderMap, HeaderValue, StatusCode, Version},
    response::{IntoResponse, Response},
};
use http_body_util::BodyExt;
use tonic::{Code, Status};
use tonic_web::GrpcWebLayer;
use tower::{ServiceBuilder, ServiceExt};

use crate::{api, App};

const GRPC_WEB: &str = "application/grpc-web+proto";
const BRANCH: &str = "x-trogon-atlas-branch";
const RESPONSE_LIMIT: usize = 36 * 1024 * 1024;

// New Atlas methods must be explicitly reviewed for browser access.
const ATLAS_READS: &[&str] = &[
    "CompareGlossaries",
    "CompileTypeLibrary",
    "DiffBranch",
    "ExploreVocabularies",
    "ExportEventModelManifests",
    "GetChangeset",
    "GetDecisionDetail",
    "GetDesignGraphDetail",
    "GetDocumentDetail",
    "GetEntity",
    "GetEntityHistory",
    "GetGlossaryTerm",
    "GetServerInfo",
    "GetSourceMapping",
    "GetSourceOverlay",
    "GetSourceRegistration",
    "GetSourceRun",
    "GetSourceSnapshot",
    "GetTeamContacts",
    "InspectDataProduct",
    "InspectGlossaryRefresh",
    "InspectGlossarySources",
    "InspectHumanInteraction",
    "ListAssigneeResponsibilities",
    "ListBranches",
    "ListChanges",
    "ListChangesets",
    "ListDecisionAmendments",
    "ListEntitiesByDomain",
    "ListEntityKinds",
    "ListGlossaryEntries",
    "ListIncomingDecisionDeclarations",
    "ListIncomingDesignGraphSubflows",
    "ListIncomingDocumentDeclarations",
    "ListNamespaces",
    "ListPersonTeams",
    "ListSourceMappings",
    "ListSourceRegistrations",
    "ListSourceRunOperations",
    "ListSourceRunResults",
    "ListSourceRuns",
    "ListSourceSnapshots",
    "ListSubjectAssignments",
    "ListSubjectDecisions",
    "ListSubjectDesignGraphs",
    "ListSubjectDocuments",
    "ListTeamMembers",
    "ListValidationRules",
    "SearchEntities",
    "TraverseDesignGraphTopology",
    "ValidateEventModel",
    "ValidateProject",
];
const DECISION_READS: &[&str] = &[
    "GetDecisionRecord",
    "ListDecisionLogs",
    "ListDecisionRecords",
];

pub(crate) fn read(path: &str) -> Option<&str> {
    let (service, method) = path.strip_prefix('/')?.split_once('/')?;
    let methods = match service {
        "trogonatlas.api.v1alpha1.AtlasService" => ATLAS_READS,
        "trogonatlas.api.adr.v1alpha1.DecisionLogService" => DECISION_READS,
        _ => return None,
    };
    methods.contains(&method).then_some(method)
}

fn public_status(headers: &mut HeaderMap) {
    let mut allowed = HeaderMap::new();
    for key in ["grpc-status", "grpc-message"] {
        if let Some(value) = headers.remove(key) {
            allowed.insert(key, value);
        }
    }
    headers.clear();
    if let Some(status) = Status::from_header_map(&allowed) {
        let message = match status.code() {
            Code::Unauthenticated => "unauthenticated",
            Code::Internal | Code::Unknown => "upstream request failed",
            _ if status.message().to_ascii_lowercase().contains("bearer ")
                || status.message().contains("://") =>
            {
                "request failed"
            }
            _ => status.message(),
        };
        let _ = Status::new(status.code(), message).add_header(headers);
    }
}

fn failure(status: Status) -> Response {
    let mut response = status.into_http();
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(GRPC_WEB));
    response
}

pub async fn handle(State(app): State<App>, req: Request) -> Response {
    let Some(path) = req.uri().path().strip_prefix("/api/rpc") else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(method) = read(path) else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let headers = req.headers();
    if headers.get_all(header::CONTENT_TYPE).iter().count() != 1
        || !headers
            .get(header::CONTENT_TYPE)
            .is_some_and(|v| v == GRPC_WEB || v == "application/grpc-web")
    {
        return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
    }
    if req.uri().query().is_some() || headers.get_all(BRANCH).iter().count() > 1 {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let branch = match headers.get(BRANCH) {
        Some(v) => match v.to_str() {
            Ok(v) if api::valid_branch(v) => Some(v),
            _ => return StatusCode::BAD_REQUEST.into_response(),
        },
        None => None,
    };
    let branch = match method {
        "GetServerInfo"
        | "ListBranches"
        | "DiffBranch"
        | "GetChangeset"
        | "ListValidationRules"
        | "ListEntityKinds" => None,
        _ => branch,
    };
    let token = match api::credential(&app, headers).await {
        Ok(token) => token,
        Err(status) => return failure(status),
    };
    let id = headers
        .get("x-request-id")
        .and_then(|id| id.to_str().ok())
        .unwrap_or_default();
    let upstream = app.upstream.with_request_id(id);
    let metadata = match upstream.request((), token.as_deref(), branch) {
        Ok(r) => r.into_parts().0.into_headers(),
        Err(status) => return failure(status),
    };
    let mut outbound = axum::http::Request::builder()
        .method("POST")
        .uri(path)
        .version(Version::HTTP_2)
        .header(header::CONTENT_TYPE, GRPC_WEB);
    if let Some(headers) = outbound.headers_mut() {
        headers.extend(metadata);
    }
    let max = match method {
        "CompileTypeLibrary" => 4 * 1024 * 1024,
        "ExploreVocabularies" => 128 * 1024,
        _ => 64 * 1024,
    };
    let deadline = app.upstream.deadline;
    let service = ServiceBuilder::new()
        .layer(GrpcWebLayer::new())
        .map_response(|mut response: Response<tonic::body::Body>| {
            public_status(response.headers_mut());
            response.map(|body| {
                body.map_frame(|mut frame| {
                    if let Some(metadata) = frame.trailers_mut() {
                        public_status(metadata);
                    }
                    frame
                })
            })
        })
        .service(app.upstream.channel.clone());

    tokio::time::timeout(deadline, async move {
        let Ok(body) = to_bytes(req.into_body(), max).await else {
            return StatusCode::PAYLOAD_TOO_LARGE.into_response();
        };
        let Ok(request) = outbound.body(Body::from(body)) else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        let Ok(response) = service.oneshot(request).await else {
            return failure(Status::unavailable("Atlas connection unavailable"));
        };
        if response.status() != StatusCode::OK {
            return failure(Status::unavailable("Atlas request failed"));
        }
        let (parts, body) = response.into_parts();
        match to_bytes(Body::new(body), RESPONSE_LIMIT).await {
            Ok(bytes) => Response::from_parts(parts, Body::from(bytes)),
            Err(_) => failure(Status::data_loss("invalid Atlas response")),
        }
    })
    .await
    .unwrap_or_else(|_| failure(Status::deadline_exceeded("Atlas request timed out")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_only_explicit_reads_on_the_matching_service() {
        let atlas = "/trogonatlas.api.v1alpha1.AtlasService";
        let decisions = "/trogonatlas.api.adr.v1alpha1.DecisionLogService";
        assert_eq!(
            read(&format!("{atlas}/ListNamespaces")),
            Some("ListNamespaces")
        );
        assert_eq!(
            read(&format!("{decisions}/GetDecisionRecord")),
            Some("GetDecisionRecord")
        );
        for path in [
            format!("{atlas}/PutEntity"),
            format!("{atlas}/CreateBranch"),
            format!("{atlas}/GetDecisionRecord"),
            format!("{decisions}/ListNamespaces"),
            format!("{atlas}/GetTypeLibraryDescriptorSet"),
            format!("{atlas}/%4cistNamespaces"),
            format!("{atlas}/ListNamespaces/../PutEntity"),
        ] {
            assert_eq!(read(&path), None, "{path}");
        }
    }

    #[test]
    fn only_public_status_metadata_reaches_the_browser() {
        let mut h = HeaderMap::new();
        h.insert("grpc-status", HeaderValue::from_static("5"));
        h.insert(
            "grpc-message",
            HeaderValue::from_static("Bearer%20redacted"),
        );
        h.insert("grpc-status-details-bin", HeaderValue::from_static("!"));
        h.insert("set-cookie", HeaderValue::from_static("unexpected"));
        public_status(&mut h);
        assert_eq!(h.len(), 2);
        let status = Status::from_header_map(&h);
        assert_eq!(status.as_ref().map(Status::code), Some(Code::NotFound));
        assert_eq!(status.as_ref().map(Status::message), Some("request failed"));
    }
}
