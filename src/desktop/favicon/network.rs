//! 每次取圖都用獨立、無憑證的 URLSession。先檢查回應，再以串流限制實際收到的位元組。
use super::MAX_DOWNLOAD;
use block2::DynBlock;
use objc2::{
    AnyThread, DefinedClass, define_class, msg_send, rc::Retained, runtime::ProtocolObject,
};
use objc2_foundation::{
    NSData, NSError, NSHTTPURLResponse, NSObject, NSObjectProtocol, NSString, NSURL,
    NSURLAuthenticationChallenge, NSURLAuthenticationMethodServerTrust, NSURLCredential,
    NSURLRequest, NSURLResponse, NSURLSession, NSURLSessionAuthChallengeDisposition as Auth,
    NSURLSessionConfiguration, NSURLSessionDataDelegate, NSURLSessionDataTask,
    NSURLSessionDelegate, NSURLSessionResponseDisposition as Response, NSURLSessionTask,
    NSURLSessionTaskDelegate,
};
use std::{ptr, sync::Mutex};

type Completion = Box<dyn FnOnce(Option<Vec<u8>>) + Send>;
type ChallengeReply = DynBlock<dyn Fn(Auth, *mut NSURLCredential)>;

struct Transfer {
    url: String,
    body: Mutex<Option<Vec<u8>>>,
    completion: Mutex<Option<Completion>>,
}

fn accepts(response: &NSURLResponse, url: &str) -> bool {
    let Some(http) = response.downcast_ref::<NSHTTPURLResponse>() else {
        return false;
    };
    http.statusCode() == 200
        && response.expectedContentLength() <= MAX_DOWNLOAD as i64
        && response
            .URL()
            .and_then(|url| url.absoluteString())
            .is_some_and(|actual| actual.to_string() == url)
        && response.MIMEType().is_some_and(|mime| {
            matches!(
                mime.to_string().to_ascii_lowercase().as_str(),
                "image/png"
                    | "image/vnd.microsoft.icon"
                    | "image/x-icon"
                    | "image/ico"
                    | "image/icon"
                    | "application/octet-stream"
            )
        })
}

fn challenge_reply(challenge: &NSURLAuthenticationChallenge, reply: &ChallengeReply) {
    let method = challenge.protectionSpace().authenticationMethod();
    // SAFETY: Foundation 的常數在程序內有效。只讓系統照常驗證伺服器 TLS。
    let disposition = if *method == *unsafe { NSURLAuthenticationMethodServerTrust } {
        Auth::PerformDefaultHandling
    } else {
        Auth::CancelAuthenticationChallenge
    };
    reply.call((disposition, ptr::null_mut()));
}

define_class!(
    // SAFETY: NSObject 無額外子類限制。URLSession 的序列佇列持有 delegate，可變資料受 Mutex 保護。
    #[unsafe(super=NSObject)]
    #[name = "OpenSlidePadIconTransfer"]
    #[ivars=Transfer]
    struct Delegate;

    // SAFETY: 沿用 NSObject 的實作。
    unsafe impl NSObjectProtocol for Delegate {}

    // SAFETY: 各方法遵照 Foundation 的簽名，每個 completion handler 均在回呼內使用一次。
    unsafe impl NSURLSessionDelegate for Delegate {
        #[unsafe(method(URLSession:didReceiveChallenge:completionHandler:))]
        fn session_challenge(
            &self,
            _: &NSURLSession,
            challenge: &NSURLAuthenticationChallenge,
            reply: &ChallengeReply,
        ) {
            challenge_reply(challenge, reply);
        }
    }

    // SAFETY: 拒絕所有重新導向及使用者認證。完成事件只會取走一次 callback。
    unsafe impl NSURLSessionTaskDelegate for Delegate {
        #[unsafe(method(URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:))]
        fn redirect(
            &self,
            _: &NSURLSession,
            _: &NSURLSessionTask,
            _: &NSHTTPURLResponse,
            _: &NSURLRequest,
            reply: &DynBlock<dyn Fn(*mut NSURLRequest)>,
        ) {
            reply.call((ptr::null_mut(),));
        }

        #[unsafe(method(URLSession:task:didReceiveChallenge:completionHandler:))]
        fn task_challenge(
            &self,
            _: &NSURLSession,
            _: &NSURLSessionTask,
            challenge: &NSURLAuthenticationChallenge,
            reply: &ChallengeReply,
        ) {
            challenge_reply(challenge, reply);
        }

        #[unsafe(method(URLSession:task:didCompleteWithError:))]
        fn complete(&self, _: &NSURLSession, _: &NSURLSessionTask, error: Option<&NSError>) {
            let body = self.ivars().body.lock().unwrap().take();
            let done = self.ivars().completion.lock().unwrap().take();
            if let Some(done) = done {
                done(body.filter(|b| error.is_none() && !b.is_empty()));
            }
        }
    }

    // SAFETY: 僅在回呼期間讀取 response 和 data。回應不符或資料超限時取消請求。
    unsafe impl NSURLSessionDataDelegate for Delegate {
        #[unsafe(method(URLSession:dataTask:didReceiveResponse:completionHandler:))]
        fn response(
            &self,
            _: &NSURLSession,
            _: &NSURLSessionDataTask,
            response: &NSURLResponse,
            reply: &DynBlock<dyn Fn(Response)>,
        ) {
            if accepts(response, &self.ivars().url) {
                *self.ivars().body.lock().unwrap() = Some(Vec::new());
                reply.call((Response::Allow,));
            } else {
                reply.call((Response::Cancel,));
            }
        }

        #[unsafe(method(URLSession:dataTask:didReceiveData:))]
        fn data(&self, _: &NSURLSession, task: &NSURLSessionDataTask, data: &NSData) {
            let mut body = self.ivars().body.lock().unwrap();
            if let Some(bytes) = body.as_mut()
                && data.length() <= MAX_DOWNLOAD - bytes.len()
            {
                bytes.extend(data.to_vec());
            } else {
                *body = None;
                drop(body);
                task.cancel();
            }
        }
    }
);

pub(super) fn download(
    url: String,
    done: impl FnOnce(Option<Vec<u8>>) + Send + 'static,
) -> Option<Retained<NSURLSessionDataTask>> {
    let Some(target) = NSURL::URLWithString(&NSString::from_str(&url)) else {
        done(None);
        return None;
    };
    let this = Delegate::alloc().set_ivars(Transfer {
        url,
        body: Mutex::new(None),
        completion: Mutex::new(Some(Box::new(done))),
    });
    // SAFETY: 呼叫 NSObject 的指定初始化方法，ivars 已初始化。
    let delegate: Retained<Delegate> = unsafe { msg_send![super(this), init] };
    let config = NSURLSessionConfiguration::ephemeralSessionConfiguration();
    config.setHTTPShouldSetCookies(false);
    config.setHTTPCookieStorage(None);
    config.setURLCredentialStorage(None);
    config.setURLCache(None);
    config.setTimeoutIntervalForRequest(3.0);
    config.setTimeoutIntervalForResource(6.0);
    // SAFETY: nil 讓 URLSession 建立專屬序列佇列。Session 在完成或取消後解除 delegate 的保留。
    let session = unsafe {
        NSURLSession::sessionWithConfiguration_delegate_delegateQueue(
            &config,
            Some(ProtocolObject::from_ref(&*delegate)),
            None,
        )
    };
    let task = session.dataTaskWithURL(&target);
    task.resume();
    session.finishTasksAndInvalidate();
    Some(task)
}

#[cfg(test)]
mod tests;
