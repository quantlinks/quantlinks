// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `h3` QUIC transport trait adapter over the workspace's `noq` QUIC stack.
//!
//! This mirrors the upstream `h3-quinn` adapter shape without pulling in a
//! second QUIC/TLS stack or its `ring` transitive target dependency.
#![allow(
    clippy::all,
    clippy::pedantic,
    clippy::nursery,
    clippy::arbitrary_source_item_ordering,
    clippy::missing_docs_in_private_items,
    missing_docs,
    unreachable_pub,
    reason = "transport trait plumbing mirrors h3 upstream adapter conventions"
)]

use alloc::sync::Arc;
use core::pin::Pin;
use core::task::{Context, Poll, ready};

use bytes::{Buf, Bytes};
use h3::error::Code;
use h3::quic::{self, ConnectionErrorIncoming, StreamErrorIncoming, StreamId, WriteBuf};
use noq::{
    Connection as NoqConnection, RecvStream as NoqRecvStream, SendStream as NoqSendStream, VarInt,
};
use tokio_util::sync::ReusableBoxFuture;

type OpenBiFuture =
    ReusableBoxFuture<'static, Result<(NoqSendStream, NoqRecvStream), noq::ConnectionError>>;
type OpenUniFuture = ReusableBoxFuture<'static, Result<NoqSendStream, noq::ConnectionError>>;
type AcceptBiFuture =
    ReusableBoxFuture<'static, Result<(NoqSendStream, NoqRecvStream), noq::ConnectionError>>;
type AcceptUniFuture = ReusableBoxFuture<'static, Result<NoqRecvStream, noq::ConnectionError>>;

/// Connection wrapper implementing `h3::quic::Connection` over owned `noq` handles.
pub struct Connection {
    conn: Arc<NoqConnection>,
    incoming_bi: Option<AcceptBiFuture>,
    incoming_uni: Option<AcceptUniFuture>,
    opening_bi: Option<OpenBiFuture>,
    opening_uni: Option<OpenUniFuture>,
}

impl Connection {
    pub(crate) fn new(conn: NoqConnection) -> Self {
        Self {
            conn: Arc::new(conn),
            incoming_bi: None,
            incoming_uni: None,
            opening_bi: None,
            opening_uni: None,
        }
    }
}

impl<B> quic::Connection<B> for Connection
where
    B: Buf,
{
    type RecvStream = RecvStream;
    type OpenStreams = OpenStreams;

    fn poll_accept_bidi(
        &mut self,
        cx: &mut Context<'_>,
    ) -> Poll<Result<Self::BidiStream, ConnectionErrorIncoming>> {
        if self.incoming_bi.is_none() {
            let conn = Arc::clone(&self.conn);
            self.incoming_bi = Some(ReusableBoxFuture::new(
                async move { conn.accept_bi().await },
            ));
        }
        let Some(future) = self.incoming_bi.as_mut() else {
            return Poll::Ready(Err(ConnectionErrorIncoming::InternalError(
                "HTTP/3 accept future missing".into(),
            )));
        };
        let result = ready!(future.poll(cx));
        self.incoming_bi = None;
        match result {
            Ok((send, recv)) => Poll::Ready(Ok(BidiStream {
                send: SendStream::new(send),
                recv: RecvStream::new(recv),
            })),
            Err(error) => Poll::Ready(Err(convert_connection_error(error))),
        }
    }

    fn poll_accept_recv(
        &mut self,
        cx: &mut Context<'_>,
    ) -> Poll<Result<Self::RecvStream, ConnectionErrorIncoming>> {
        if self.incoming_uni.is_none() {
            let conn = Arc::clone(&self.conn);
            self.incoming_uni = Some(ReusableBoxFuture::new(
                async move { conn.accept_uni().await },
            ));
        }
        let Some(future) = self.incoming_uni.as_mut() else {
            return Poll::Ready(Err(ConnectionErrorIncoming::InternalError(
                "HTTP/3 accept future missing".into(),
            )));
        };
        let result = ready!(future.poll(cx));
        self.incoming_uni = None;
        Poll::Ready(
            result
                .map(RecvStream::new)
                .map_err(convert_connection_error),
        )
    }

    fn opener(&self) -> Self::OpenStreams {
        OpenStreams {
            conn: Arc::clone(&self.conn),
            opening_bi: None,
            opening_uni: None,
        }
    }
}

impl<B> quic::OpenStreams<B> for Connection
where
    B: Buf,
{
    type SendStream = SendStream<B>;
    type BidiStream = BidiStream<B>;

    fn poll_open_bidi(
        &mut self,
        cx: &mut Context<'_>,
    ) -> Poll<Result<Self::BidiStream, StreamErrorIncoming>> {
        if self.opening_bi.is_none() {
            let conn = Arc::clone(&self.conn);
            self.opening_bi = Some(ReusableBoxFuture::new(async move { conn.open_bi().await }));
        }
        let Some(future) = self.opening_bi.as_mut() else {
            return Poll::Ready(Err(StreamErrorIncoming::ConnectionErrorIncoming {
                connection_error: ConnectionErrorIncoming::InternalError(
                    "HTTP/3 open future missing".into(),
                ),
            }));
        };
        let result = ready!(future.poll(cx));
        self.opening_bi = None;
        match result {
            Ok((send, recv)) => Poll::Ready(Ok(BidiStream {
                send: SendStream::new(send),
                recv: RecvStream::new(recv),
            })),
            Err(error) => Poll::Ready(Err(StreamErrorIncoming::ConnectionErrorIncoming {
                connection_error: convert_connection_error(error),
            })),
        }
    }

    fn poll_open_send(
        &mut self,
        cx: &mut Context<'_>,
    ) -> Poll<Result<Self::SendStream, StreamErrorIncoming>> {
        if self.opening_uni.is_none() {
            let conn = Arc::clone(&self.conn);
            self.opening_uni = Some(ReusableBoxFuture::new(async move { conn.open_uni().await }));
        }
        let Some(future) = self.opening_uni.as_mut() else {
            return Poll::Ready(Err(StreamErrorIncoming::ConnectionErrorIncoming {
                connection_error: ConnectionErrorIncoming::InternalError(
                    "HTTP/3 open future missing".into(),
                ),
            }));
        };
        let result = ready!(future.poll(cx));
        self.opening_uni = None;
        Poll::Ready(result.map(SendStream::new).map_err(|error| {
            StreamErrorIncoming::ConnectionErrorIncoming {
                connection_error: convert_connection_error(error),
            }
        }))
    }

    fn close(&mut self, code: Code, reason: &[u8]) {
        self.conn.close(
            VarInt::from_u64(code.value()).unwrap_or(VarInt::MAX),
            reason,
        );
    }
}

/// Stream opener backed by a shared `noq` connection handle.
pub struct OpenStreams {
    conn: Arc<NoqConnection>,
    opening_bi: Option<OpenBiFuture>,
    opening_uni: Option<OpenUniFuture>,
}

impl Clone for OpenStreams {
    fn clone(&self) -> Self {
        Self {
            conn: Arc::clone(&self.conn),
            opening_bi: None,
            opening_uni: None,
        }
    }
}

impl<B> quic::OpenStreams<B> for OpenStreams
where
    B: Buf,
{
    type SendStream = SendStream<B>;
    type BidiStream = BidiStream<B>;

    fn poll_open_bidi(
        &mut self,
        cx: &mut Context<'_>,
    ) -> Poll<Result<Self::BidiStream, StreamErrorIncoming>> {
        if self.opening_bi.is_none() {
            let conn = Arc::clone(&self.conn);
            self.opening_bi = Some(ReusableBoxFuture::new(async move { conn.open_bi().await }));
        }
        let Some(future) = self.opening_bi.as_mut() else {
            return Poll::Ready(Err(StreamErrorIncoming::ConnectionErrorIncoming {
                connection_error: ConnectionErrorIncoming::InternalError(
                    "HTTP/3 open future missing".into(),
                ),
            }));
        };
        let result = ready!(future.poll(cx));
        self.opening_bi = None;
        match result {
            Ok((send, recv)) => Poll::Ready(Ok(BidiStream {
                send: SendStream::new(send),
                recv: RecvStream::new(recv),
            })),
            Err(error) => Poll::Ready(Err(StreamErrorIncoming::ConnectionErrorIncoming {
                connection_error: convert_connection_error(error),
            })),
        }
    }

    fn poll_open_send(
        &mut self,
        cx: &mut Context<'_>,
    ) -> Poll<Result<Self::SendStream, StreamErrorIncoming>> {
        if self.opening_uni.is_none() {
            let conn = Arc::clone(&self.conn);
            self.opening_uni = Some(ReusableBoxFuture::new(async move { conn.open_uni().await }));
        }
        let Some(future) = self.opening_uni.as_mut() else {
            return Poll::Ready(Err(StreamErrorIncoming::ConnectionErrorIncoming {
                connection_error: ConnectionErrorIncoming::InternalError(
                    "HTTP/3 open future missing".into(),
                ),
            }));
        };
        let result = ready!(future.poll(cx));
        self.opening_uni = None;
        Poll::Ready(result.map(SendStream::new).map_err(|error| {
            StreamErrorIncoming::ConnectionErrorIncoming {
                connection_error: convert_connection_error(error),
            }
        }))
    }

    fn close(&mut self, code: Code, reason: &[u8]) {
        self.conn.close(
            VarInt::from_u64(code.value()).unwrap_or(VarInt::MAX),
            reason,
        );
    }
}

/// Bidirectional stream wrapper.
pub struct BidiStream<B: Buf> {
    send: SendStream<B>,
    recv: RecvStream,
}

impl<B: Buf> quic::BidiStream<B> for BidiStream<B> {
    type SendStream = SendStream<B>;
    type RecvStream = RecvStream;

    fn split(self) -> (Self::SendStream, Self::RecvStream) {
        (self.send, self.recv)
    }
}

impl<B: Buf> quic::RecvStream for BidiStream<B> {
    type Buf = Bytes;

    fn poll_data(
        &mut self,
        cx: &mut Context<'_>,
    ) -> Poll<Result<Option<Self::Buf>, StreamErrorIncoming>> {
        self.recv.poll_data(cx)
    }

    fn stop_sending(&mut self, error_code: u64) {
        self.recv.stop_sending(error_code);
    }

    fn recv_id(&self) -> StreamId {
        self.recv.recv_id()
    }
}

impl<B: Buf> quic::SendStream<B> for BidiStream<B> {
    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), StreamErrorIncoming>> {
        self.send.poll_ready(cx)
    }

    fn poll_finish(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), StreamErrorIncoming>> {
        self.send.poll_finish(cx)
    }

    fn reset(&mut self, reset_code: u64) {
        self.send.reset(reset_code);
    }

    fn send_data<D: Into<WriteBuf<B>>>(&mut self, data: D) -> Result<(), StreamErrorIncoming> {
        self.send.send_data(data)
    }

    fn send_id(&self) -> StreamId {
        self.send.send_id()
    }
}

impl<B: Buf> quic::SendStreamUnframed<B> for BidiStream<B> {
    fn poll_send<D: Buf>(
        &mut self,
        cx: &mut Context<'_>,
        buf: &mut D,
    ) -> Poll<Result<usize, StreamErrorIncoming>> {
        self.send.poll_send(cx, buf)
    }
}

impl<B: Buf> quic::Is0rtt for BidiStream<B> {
    fn is_0rtt(&self) -> bool {
        self.recv.is_0rtt()
    }
}

/// Receive stream wrapper implementing buffered chunk reads.
pub struct RecvStream {
    stream: NoqRecvStream,
    id: StreamId,
    is_0rtt: bool,
    pending_stop: Option<VarInt>,
}

impl RecvStream {
    fn new(stream: NoqRecvStream) -> Self {
        let id = h3_stream_id(u64::from(stream.id()));
        let is_0rtt = stream.is_0rtt();
        Self {
            stream,
            id,
            is_0rtt,
            pending_stop: None,
        }
    }
}

impl quic::RecvStream for RecvStream {
    type Buf = Bytes;

    fn poll_data(
        &mut self,
        cx: &mut Context<'_>,
    ) -> Poll<Result<Option<Self::Buf>, StreamErrorIncoming>> {
        if let Some(error_code) = self.pending_stop.take() {
            let _ignored = self.stream.stop(error_code);
        }
        let mut buffer = [0_u8; 16_384];
        match self.stream.poll_read(cx, &mut buffer) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(Ok(0)) => Poll::Ready(Ok(None)),
            Poll::Ready(Ok(read)) => {
                let bytes = buffer.get(..read).unwrap_or(&[]);
                Poll::Ready(Ok(Some(Bytes::copy_from_slice(bytes))))
            }
            Poll::Ready(Err(error)) => Poll::Ready(Err(convert_read_error_to_stream_error(error))),
        }
    }

    fn stop_sending(&mut self, error_code: u64) {
        let Some(varint) = VarInt::from_u64(error_code).ok() else {
            return;
        };
        if self.stream.stop(varint).is_ok() {
            self.pending_stop = None;
        } else {
            self.pending_stop = Some(varint);
        }
    }

    fn recv_id(&self) -> StreamId {
        self.id
    }
}

impl quic::Is0rtt for RecvStream {
    fn is_0rtt(&self) -> bool {
        self.is_0rtt
    }
}

/// Send stream wrapper implementing framed writes over `noq`.
pub struct SendStream<B: Buf> {
    stream: NoqSendStream,
    writing: Option<WriteBuf<B>>,
}

impl<B: Buf> SendStream<B> {
    fn new(stream: NoqSendStream) -> Self {
        Self {
            stream,
            writing: None,
        }
    }
}

impl<B: Buf> quic::SendStream<B> for SendStream<B> {
    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), StreamErrorIncoming>> {
        if let Some(data) = self.writing.as_mut() {
            while data.has_remaining() {
                let written = ready!(Pin::new(&mut self.stream).poll_write(cx, data.chunk()))
                    .map_err(convert_write_error_to_stream_error)?;
                data.advance(written);
            }
        }
        self.writing = None;
        Poll::Ready(Ok(()))
    }

    fn poll_finish(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), StreamErrorIncoming>> {
        ready!(self.poll_ready(cx))?;
        Poll::Ready(
            self.stream
                .finish()
                .map_err(|error| StreamErrorIncoming::Unknown(Box::new(error))),
        )
    }

    fn reset(&mut self, reset_code: u64) {
        let _ignored = self
            .stream
            .reset(VarInt::from_u64(reset_code).unwrap_or(VarInt::MAX));
    }

    fn send_data<D: Into<WriteBuf<B>>>(&mut self, data: D) -> Result<(), StreamErrorIncoming> {
        if self.writing.is_some() {
            return Err(StreamErrorIncoming::ConnectionErrorIncoming {
                connection_error: ConnectionErrorIncoming::InternalError(
                    "send_data called while send stream is not ready".into(),
                ),
            });
        }
        self.writing = Some(data.into());
        Ok(())
    }

    fn send_id(&self) -> StreamId {
        h3_stream_id(self.stream.id().into())
    }
}

impl<B: Buf> quic::SendStreamUnframed<B> for SendStream<B> {
    fn poll_send<D: Buf>(
        &mut self,
        cx: &mut Context<'_>,
        buf: &mut D,
    ) -> Poll<Result<usize, StreamErrorIncoming>> {
        if self.writing.is_some() {
            return Poll::Ready(Err(StreamErrorIncoming::ConnectionErrorIncoming {
                connection_error: ConnectionErrorIncoming::InternalError(
                    "poll_send called while send stream is not ready".into(),
                ),
            }));
        }
        match ready!(Pin::new(&mut self.stream).poll_write(cx, buf.chunk())) {
            Ok(written) => {
                buf.advance(written);
                Poll::Ready(Ok(written))
            }
            Err(error) => Poll::Ready(Err(convert_write_error_to_stream_error(error))),
        }
    }
}

fn convert_connection_error(error: noq::ConnectionError) -> ConnectionErrorIncoming {
    match error {
        noq::ConnectionError::ApplicationClosed(close) => {
            ConnectionErrorIncoming::ApplicationClose {
                error_code: close.error_code.into_inner(),
            }
        }
        noq::ConnectionError::ConnectionClosed(close) => {
            ConnectionErrorIncoming::ConnectionClosed {
                error_code: u64::from(close.error_code),
            }
        }
        noq::ConnectionError::TimedOut => ConnectionErrorIncoming::Timeout,
        other => ConnectionErrorIncoming::Undefined(Arc::new(other)),
    }
}

fn convert_read_error_to_stream_error(error: noq::ReadError) -> StreamErrorIncoming {
    match error {
        noq::ReadError::Reset(code) => StreamErrorIncoming::StreamTerminated {
            error_code: code.into_inner(),
        },
        noq::ReadError::ConnectionLost(connection_error) => {
            StreamErrorIncoming::ConnectionErrorIncoming {
                connection_error: convert_connection_error(connection_error),
            }
        }
        other @ (noq::ReadError::ClosedStream | noq::ReadError::ZeroRttRejected) => {
            StreamErrorIncoming::Unknown(Box::new(other))
        }
    }
}

fn convert_write_error_to_stream_error(error: noq::WriteError) -> StreamErrorIncoming {
    match error {
        noq::WriteError::Stopped(code) => StreamErrorIncoming::StreamTerminated {
            error_code: code.into_inner(),
        },
        noq::WriteError::ConnectionLost(connection_error) => {
            StreamErrorIncoming::ConnectionErrorIncoming {
                connection_error: convert_connection_error(connection_error),
            }
        }
        other @ (noq::WriteError::ClosedStream | noq::WriteError::ZeroRttRejected) => {
            StreamErrorIncoming::Unknown(Box::new(other))
        }
    }
}

/// Converts a QUIC stream id into an `h3` stream id with a safe zero fallback.
#[allow(
    clippy::expect_used,
    reason = "h3 stream ids accept every QUIC VarInt and zero is always a valid stream id"
)]
fn h3_stream_id(raw: u64) -> StreamId {
    StreamId::try_from(raw)
        .unwrap_or_else(|_| StreamId::try_from(0_u64).expect("zero h3 stream id is valid"))
}
